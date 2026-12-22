use std::{
    collections::HashMap,
    fmt::Display,
    io::{self, Read},
    path::PathBuf,
    sync::Arc,
    thread,
    time::Duration,
};

use im::Vector;

use itertools::Itertools;
use log::info;
use parking_lot::Mutex;
use psst_core::{
    oauth::{self, WebApiToken},
    session::{
        client_token::{ClientTokenProvider, ClientTokenProviderHandle},
        login5::Login5,
        SessionService,
    },
    system_info::{OS, SPOTIFY_SEMANTIC_VERSION},
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::json;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    OnceLock,
};
use time::{Date, Month};
use ureq::{
    http::{Response, StatusCode},
    Agent, Body,
};

use crate::{
    app::Route,
    data::{
        self, utils::sanitize_html_string, Album, AlbumLink, AlbumType, Artist, ArtistAlbums,
        ArtistInfo, ArtistLink, ArtistOverview, ArtistStats, Cached, DatePrecision, Image,
        MixedView, Page, Playlist, PublicUser, SearchResults, SearchTopic, SpotifyUrl, Track,
        TrackId, TrackLyrics, UserProfile,
    },
    error::{Barred, Error},
};

use super::{cache::WebApiCache, local::LocalTrackManager};
use sanitize_html::{rules::predefined::DEFAULT, sanitize_str};

/// Receives every refreshed (or revoked) Web API token, to store it in the config.
pub type TokenSink = Box<dyn Fn(Option<WebApiToken>) + Send + Sync>;

pub struct WebApi {
    agent: Agent,
    cache: WebApiCache,
    local_track_manager: Mutex<LocalTrackManager>,
    /// The most items loaded for one list; Settings can change it.
    paginated_limit: AtomicUsize,
    /// Which form of the library call Spotify last took.
    library_form: AtomicUsize,
    /// Until when Spotify asked this app to stop calling the Web API.
    cooldown: Mutex<Option<std::time::Instant>>,
    /// Why Spotify turns this account away, while it does.
    barred: Mutex<Option<Barred>>,
    webapi_token: Mutex<Option<WebApiToken>>,
    webapi_client_id: Mutex<Option<String>>,
    // First-party session credentials, used for `api-partner.spotify.com`
    // (pathfinder GraphQL) calls, which reject the Web API OAuth token.
    session: Mutex<Option<SessionService>>,
    login5: Login5,
    client_token_provider: ClientTokenProviderHandle,
    // Hands refreshed tokens to the app, which owns the config.
    token_sink: OnceLock<TokenSink>,
}

impl WebApi {
    pub fn new(
        proxy_url: Option<&str>,
        cache_base: Option<PathBuf>,
        paginated_limit: usize,
    ) -> Self {
        // Statuses are checked in `with_retry`, which needs to see 429s.
        let mut agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .http_status_as_error(false);
        if let Some(proxy_url) = proxy_url {
            let proxy = ureq::Proxy::new(proxy_url).ok();
            agent = agent.proxy(proxy);
        }
        let client_token_provider = ClientTokenProvider::new_shared(proxy_url);
        Self {
            agent: agent.build().into(),
            cache: WebApiCache::new(cache_base),
            local_track_manager: Mutex::new(LocalTrackManager::new()),
            paginated_limit: AtomicUsize::new(paginated_limit),
            library_form: AtomicUsize::new(0),
            cooldown: Mutex::new(None),
            barred: Mutex::new(None),
            webapi_token: Mutex::new(None),
            webapi_client_id: Mutex::new(None),
            session: Mutex::new(None),
            login5: Login5::new(Some(Arc::clone(&client_token_provider)), proxy_url),
            client_token_provider,
            token_sink: OnceLock::new(),
        }
    }

    fn list_cap(&self) -> usize {
        self.paginated_limit.load(Ordering::Relaxed)
    }

    /// Changes the most items loaded for one list, for loads after this.
    pub fn set_list_cap(&self, cap: usize) {
        self.paginated_limit.store(cap, Ordering::Relaxed);
    }

    // Similar to how librespot does this https://github.com/librespot-org/librespot/blob/dev/core/src/version.rs
    fn user_agent() -> String {
        let platform = match OS {
            "macos" => "OSX",
            "windows" => "Win32",
            _ => "Linux",
        };
        format!(
            "Spotify/{} {}/0 (psst/{})",
            SPOTIFY_SEMANTIC_VERSION,
            platform,
            env!("CARGO_PKG_VERSION")
        )
    }

    /// Update the cached Web API token and client ID (called from GUI on config changes).
    pub fn set_webapi_credentials(&self, client_id: Option<String>, token: Option<WebApiToken>) {
        *self.webapi_client_id.lock() = client_id;
        *self.webapi_token.lock() = token;
        *self.barred.lock() = None;
    }

    /// Why Spotify turns this account away from everything, if it did when last asked.
    pub fn barred(&self) -> Option<Barred> {
        *self.barred.lock()
    }

    #[cfg(feature = "demo")]
    pub fn set_barred(&self, barred: Option<Barred>) {
        *self.barred.lock() = barred;
    }

    /// Notes what the Web API said to a request it turned down, in the log, and whether it
    /// turns the whole account away.
    fn turned_down(&self, what: &str, status: u16, body: &str) -> Option<Barred> {
        let said: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let said: String = said.chars().take(200).collect();
        log::info!("Spotify answered {status} to {what}: {said}");
        let barred = Barred::read(body).filter(|_| status == 403);
        if barred.is_some() {
            *self.barred.lock() = barred;
        }
        barred
    }

    pub fn set_token_sink(&self, sink: TokenSink) {
        let _ = self.token_sink.set(sink);
    }

    /// Store a refreshed token in the config, or clear it to ask for a new
    /// login.
    fn persist_webapi_token(&self, token: Option<WebApiToken>) {
        if let Some(sink) = self.token_sink.get() {
            sink(token);
        }
    }

    /// Install the authenticated core session, used to mint the first-party
    /// tokens that `api-partner.spotify.com` requires.
    pub fn set_session(&self, session: SessionService) {
        *self.session.lock() = Some(session);
    }

    /// Mint the `(bearer, client-token)` pair accepted by `api-partner`.  Uses
    /// the Login5 access token from the core session plus a protobuf client
    /// token — the same credentials the web player and `Cdn` use.
    fn partner_token(&self) -> Result<(String, String), Error> {
        let session =
            self.session.lock().clone().ok_or_else(|| {
                Error::WebApiError("No active session for api-partner".to_string())
            })?;
        let access_token = self
            .login5
            .get_access_token(&session)
            .map_err(|err| Error::WebApiError(err.to_string()))?;
        let client_token = self
            .client_token_provider
            .get()
            .map_err(|err| Error::WebApiError(err.to_string()))?;
        Ok((access_token.access_token, client_token))
    }

    fn access_token(&self) -> Result<String, Error> {
        let mut token_guard = self.webapi_token.lock();
        if let Some(ref token) = *token_guard {
            if !token.is_expired() {
                return Ok(token.access_token.clone());
            }
            // Try to refresh
            let client_id_guard = self.webapi_client_id.lock();
            if let (Some(ref client_id), Some(ref refresh_token)) =
                (&*client_id_guard, &token.refresh_token)
            {
                log::info!("Web API token expired, attempting refresh...");
                match oauth::refresh_webapi_token(client_id, refresh_token) {
                    Ok(new_token) => {
                        let access_token = new_token.access_token.clone();
                        self.persist_webapi_token(Some(new_token.clone()));
                        *token_guard = Some(new_token);
                        return Ok(access_token);
                    }
                    Err(e @ psst_core::error::Error::OAuthInvalidGrant) => {
                        drop(client_id_guard);
                        *token_guard = None;
                        self.persist_webapi_token(None);
                        return Err(Error::WebApiError(e.to_string()));
                    }
                    Err(e) => {
                        log::error!("Failed to refresh Web API token: {e}");
                    }
                }
            }
        }
        Err(Error::WebApiError(
            "No valid Web API token available. Did you enable Web API for the Spotify Developer Client?".to_string(),
        ))
    }

    fn request(&self, request: &RequestBuilder) -> Result<Response<Body>, Error> {
        // `api-partner.spotify.com` rejects the Web API OAuth token, so those
        // requests carry the first-party Login5 bearer + client-token instead.
        // Credentials are only ever sent to Spotify, not to e.g. image CDNs.
        let (token, client_token) = if !request.base_uri.ends_with(".spotify.com") {
            (None, None)
        } else if request.partner_auth {
            let (bearer, client_token) = self.partner_token()?;
            (Some(bearer), Some(client_token))
        } else {
            (Some(self.access_token()?), None)
        };
        let url = request.build();

        fn configure_request<B>(
            mut req: ureq::RequestBuilder<B>,
            token: Option<&str>,
            client_token: Option<&str>,
            headers: &HashMap<String, String>,
        ) -> ureq::RequestBuilder<B> {
            if let Some(token) = token {
                req = req.header("Authorization", &format!("Bearer {token}"));
            }
            if let Some(client_token) = client_token {
                req = req.header("client-token", client_token);
            }
            headers
                .iter()
                .fold(req, |current_req, (k, v)| current_req.header(k, v))
        }

        let token = token.as_deref();
        let ct = client_token.as_deref();
        let headers = request.get_headers();
        match request.get_method() {
            Method::Get => configure_request(self.agent.get(&url), token, ct, headers)
                .call()
                .map_err(|err| Error::WebApiError(err.to_string())),
            Method::Post => configure_request(self.agent.post(&url), token, ct, headers)
                .send_json(request.get_body())
                .map_err(|err| Error::WebApiError(err.to_string())),
            Method::Delete => configure_request(self.agent.delete(&url), token, ct, headers)
                .force_send_body()
                .send_json(request.get_body())
                .map_err(|err| Error::WebApiError(err.to_string())),
        }
    }

    fn with_retry(&self, request: &RequestBuilder) -> Result<Response<Body>, Error> {
        const MAX_RETRIES: u32 = 4;
        // Spotify can ask to wait for hours; don't block a worker that long.
        const MAX_RETRY_AFTER_SECS: u64 = 30;

        // Only the Web API proper counts against the developer app's quota.
        let quota = !request.partner_auth && request.base_uri == "api.spotify.com";
        if quota {
            let until = *self.cooldown.lock();
            if let Some(left) =
                until.and_then(|t| t.checked_duration_since(std::time::Instant::now()))
            {
                return Err(Error::WebApiError(slow_down(left)));
            }
        }
        let mut attempt = 0;
        loop {
            let response = self.request(request)?;
            let status = response.status();
            if status == StatusCode::TOO_MANY_REQUESTS {
                let secs = response
                    .headers()
                    .get("Retry-After")
                    .and_then(|secs| secs.to_str().ok()?.trim().parse::<u64>().ok())
                    .unwrap_or(1 << attempt);
                if secs <= MAX_RETRY_AFTER_SECS && attempt < MAX_RETRIES {
                    log::warn!("rate limited by Spotify, retrying in {secs}s");
                    thread::sleep(Duration::from_secs(secs));
                    attempt += 1;
                    continue;
                }
                if quota {
                    // Asking again early only makes Spotify wait longer, so every call
                    // holds off until then, up to ten minutes before trying once more.
                    let wait = Duration::from_secs(secs.clamp(30, 600));
                    log::warn!("Spotify asked to wait {secs}s; holding Web API calls");
                    *self.cooldown.lock() = Some(std::time::Instant::now() + wait);
                    return Err(Error::WebApiError(slow_down(wait)));
                }
            }
            if !status.is_success() {
                let code = status.as_u16();
                if quota {
                    let body = response.into_body().read_to_string().unwrap_or_default();
                    if let Some(barred) = self.turned_down(&request.path, code, &body) {
                        return Err(Error::Barred(barred));
                    }
                }
                return Err(Error::WebApiStatus(code));
            }
            if quota {
                *self.barred.lock() = None;
            }
            return Ok(response);
        }
    }

    /// A call to the Web API's Connect player, `/v1/me/player{path}`. `None` is an empty
    /// answer, which Spotify gives when nothing plays and to most commands.
    pub fn player_request(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<Option<serde_json::Value>, Error> {
        let url = format!("https://api.spotify.com/v1/me/player{path}");
        // While Spotify has asked to wait, don't ask: it only makes the wait longer.
        let until = *self.cooldown.lock();
        if until.is_some_and(|t| t > std::time::Instant::now()) {
            return Err(Error::WebApiStatus(429));
        }
        let auth = format!("Bearer {}", self.access_token()?);
        let body = body.unwrap_or_else(|| json!({}));
        let response = match method {
            "GET" => self.agent.get(&url).header("Authorization", &auth).call(),
            "POST" => self
                .agent
                .post(&url)
                .header("Authorization", &auth)
                .send_json(&body),
            _ => self
                .agent
                .put(&url)
                .header("Authorization", &auth)
                .send_json(&body),
        };
        let mut response = response.map_err(|err| Error::WebApiError(err.to_string()))?;
        let status = response.status().as_u16();
        if status == 429 {
            let secs = response
                .headers()
                .get("Retry-After")
                .and_then(|secs| secs.to_str().ok()?.trim().parse::<u64>().ok())
                .unwrap_or(5);
            let wait = Duration::from_secs(secs.clamp(1, 600));
            *self.cooldown.lock() = Some(std::time::Instant::now() + wait);
        }
        if !(200..300).contains(&status) {
            let text = response.body_mut().read_to_string().unwrap_or_default();
            let what = path.split('?').next().unwrap_or_default();
            if let Some(barred) = self.turned_down(&format!("{method} player{what}"), status, &text) {
                return Err(Error::Barred(barred));
            }
            return Err(match refusal(&text) {
                Some(reason) => Error::Refused(status, reason),
                None => Error::WebApiStatus(status),
            });
        }
        *self.barred.lock() = None;
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|err| Error::WebApiError(err.to_string()))?;
        Ok(serde_json::from_str(&text).ok())
    }

    /// Send a request with an empty JSON object, throw away the response body.
    /// Use for POST/PUT/DELETE requests.
    fn send_empty_json(&self, request: &RequestBuilder) -> Result<(), Error> {
        self.with_retry(request).map(|_| ())
    }

    /// Send a request and return the deserialized JSON body.  Use for GET
    /// requests.
    fn load<T: DeserializeOwned>(&self, request: &RequestBuilder) -> Result<T, Error> {
        let mut response = self.with_retry(request)?;
        response
            .body_mut()
            .read_json()
            .map_err(|err| Error::WebApiError(err.to_string()))
    }

    /// Send a request using `self.load()`, but only if it isn't already present
    /// in cache.
    fn load_cached<T: Clone + DeserializeOwned>(
        &self,
        request: &RequestBuilder,
        bucket: &str,
        key: &str,
    ) -> Result<Cached<T>, Error> {
        if let Some(file) = self.cache.get(bucket, key) {
            let cached_at = file.metadata()?.modified()?;
            let value = serde_json::from_reader(file)?;
            Ok(Cached::new(value, cached_at))
        } else {
            let response = self.with_retry(request)?;
            let body = {
                let mut reader = response.into_body().into_reader();
                let mut body = Vec::new();
                reader.read_to_end(&mut body)?;
                body
            };
            let value = serde_json::from_slice(&body)?;
            self.cache.set(bucket, key, &body);
            Ok(Cached::fresh(value))
        }
    }

    /// Iterate a paginated result set by sending `request` with added
    /// pagination parameters.  Mostly used through `load_all_pages`.
    fn for_all_pages<T: DeserializeOwned + Clone>(
        &self,
        request: &RequestBuilder,
        func: impl FnMut(Page<T>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.for_pages(request, 0, func)
    }

    /// Like `for_all_pages`, from `start` items in.
    fn for_pages<T: DeserializeOwned + Clone>(
        &self,
        request: &RequestBuilder,
        start: usize,
        mut func: impl FnMut(Page<T>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        // Lists load whole, up to the cap in Settings. Tables only draw the rows
        // on screen, so long lists stay cheap to show.
        let mut limit = 50;
        let mut offset = start;
        loop {
            let req = request
                .clone()
                .query("limit".to_string(), limit.to_string())
                .query("offset".to_string(), offset.to_string());
            let page: Page<T> = self.load(&req)?;
            let total = page.total;
            // Unavailable items are dropped while parsing, so step by the page
            // size Spotify used rather than by how many items came back.
            let step = page.limit.clamp(1, 50);
            func(page)?;
            offset += step;
            limit = step;
            if offset >= total || offset >= self.list_cap() {
                break Ok(());
            }
        }
    }

    /// Very similar to `for_all_pages`, but only returns a certain number of results
    fn for_some_pages<T: DeserializeOwned + Clone>(
        &self,
        request: &RequestBuilder,
        lim: usize,
        mut func: impl FnMut(Page<T>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let mut limit = 50;
        let mut offset = 0;
        if lim < limit {
            limit = lim;
            let req = request
                .clone()
                .query("limit".to_string(), limit.to_string())
                .query("offset".to_string(), offset.to_string());

            let page: Page<T> = self.load(&req)?;

            func(page)?;
        } else {
            loop {
                let req = request
                    .clone()
                    .query("limit".to_string(), limit.to_string())
                    .query("offset".to_string(), offset.to_string());

                let page: Page<T> = self.load(&req)?;

                let page_total = limit / lim;
                let page_offset = page.offset;
                let page_limit = page.limit;
                func(page)?;

                if page_total > offset && offset < self.list_cap() {
                    limit = page_limit;
                    offset = page_offset + page_limit;
                } else {
                    break;
                }
            }
        }
        Ok(())
    }
    /// Load a paginated result set by sending `request` with added pagination
    /// parameters and return the aggregated results.  Use with GET requests.
    fn load_all_pages<T: DeserializeOwned + Clone>(
        &self,
        request: &RequestBuilder,
    ) -> Result<Vector<T>, Error> {
        let mut results = Vector::new();

        self.for_all_pages(request, |page| {
            results.append(page.items);
            Ok(())
        })?;

        Ok(results)
    }

    /// Does a similar thing as `load_all_pages`, but limiting the number of results
    fn load_some_pages<T: DeserializeOwned + Clone>(
        &self,
        request: &RequestBuilder,
        number: usize,
    ) -> Result<Vector<T>, Error> {
        let mut results = Vector::new();

        self.for_some_pages(request, number, |page| {
            results.append(page.items);
            Ok(())
        })?;

        Ok(results)
    }

    /// Load local track files from the official client's database.
    pub fn load_local_tracks(&self, username: &str) {
        if let Err(err) = self
            .local_track_manager
            .lock()
            .load_tracks_for_user(username)
        {
            log::error!("failed to read local tracks: {err}");
        }
    }

    fn load_and_return_home_section(&self, request: &RequestBuilder) -> Result<MixedView, Error> {
        #[derive(Deserialize)]
        pub struct Welcome {
            data: WelcomeData,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct WelcomeData {
            home_sections: HomeSections,
        }

        #[derive(Deserialize)]
        pub struct HomeSections {
            sections: Vec<Section>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Section {
            data: SectionData,
            section_items: SectionItems,
        }

        #[derive(Deserialize)]
        pub struct SectionData {
            title: Title,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Title {
            text: String,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct SectionItems {
            items: Vec<Item>,
        }

        #[derive(Deserialize)]
        pub struct Item {
            content: Content,
        }

        #[derive(Deserialize)]
        pub struct Content {
            data: ContentData,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct ContentData {
            #[serde(rename = "__typename")]
            typename: DataTypename,
            name: Option<String>,
            uri: Option<String>,

            // Playlist-specific fields
            attributes: Option<Vec<Attribute>>,
            description: Option<String>,
            images: Option<Images>,
            owner_v2: Option<OwnerV2>,

            // Artist-specific fields
            artists: Option<Artists>,
            profile: Option<Profile>,
            visuals: Option<Visuals>,

            // Album art
            cover_art: Option<CoverArt>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Visuals {
            avatar_image: CoverArt,
        }

        #[derive(Deserialize)]
        pub struct Artists {
            items: Vec<ArtistsItem>,
        }

        #[derive(Deserialize)]
        pub struct ArtistsItem {
            profile: Profile,
            uri: String,
        }

        #[derive(Deserialize)]
        pub struct Profile {
            name: String,
        }

        #[derive(Deserialize)]
        pub struct Attribute {
            key: String,
            value: String,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct CoverArt {
            sources: Vec<Source>,
        }

        #[derive(Deserialize)]
        pub struct Source {
            url: String,
        }

        #[derive(Deserialize)]
        #[allow(dead_code)]
        pub enum MediaType {
            #[serde(rename = "AUDIO")]
            Audio,
            #[serde(rename = "MIXED")]
            Mixed,
        }

        #[derive(Deserialize)]
        pub enum DataTypename {
            Podcast,
            Playlist,
            Artist,
            Album,
            NotFound,
        }

        #[derive(Deserialize)]
        pub struct Images {
            items: Vec<ImagesItem>,
        }

        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct ImagesItem {
            sources: Vec<Source>,
        }

        #[derive(Deserialize)]
        pub struct OwnerV2 {
            data: OwnerV2Data,
        }

        #[derive(Deserialize)]
        pub struct OwnerV2Data {
            #[serde(rename = "__typename")]
            name: String,
        }

        // Extract the playlists
        let result: Welcome = match self.load(request) {
            Ok(res) => res,
            Err(e) => {
                info!("Error loading home section: {e}");
                return Err(e);
            }
        };

        let mut title: Arc<str> = Arc::from("");
        let mut playlist: Vector<Playlist> = Vector::new();
        let mut album: Vector<Arc<Album>> = Vector::new();
        let mut artist: Vector<Artist> = Vector::new();

        result
            .data
            .home_sections
            .sections
            .iter()
            .for_each(|section| {
                title = section.data.title.text.clone().into();

                section.section_items.items.iter().for_each(|item| {
                    let Some(uri) = &item.content.data.uri else {
                        return;
                    };
                    let id = uri.split(':').next_back().unwrap_or("").to_string();

                    match item.content.data.typename {
                        DataTypename::Playlist => {
                            playlist.push_back(Playlist {
                                id: id.into(),
                                name: Arc::from(item.content.data.name.clone().unwrap_or_default()),
                                images: Some(item.content.data.images.as_ref().map_or_else(
                                    Vector::new,
                                    |images| {
                                        images
                                            .items
                                            .iter()
                                            .map(|img| data::utils::Image {
                                                url: Arc::from(
                                                    img.sources
                                                        .first()
                                                        .map(|s| s.url.as_str())
                                                        .unwrap_or_default(),
                                                ),
                                                width: None,
                                                height: None,
                                            })
                                            .collect()
                                    },
                                )),
                                description: {
                                    let desc = sanitize_html_string(
                                        item.content
                                            .data
                                            .description
                                            .as_deref()
                                            .unwrap_or_default(),
                                    );

                                    // This is roughly 3 lines of description, truncated if too long
                                    if desc.chars().count() > 55 {
                                        Arc::from(desc.chars().take(52).collect::<String>() + "...")
                                    } else {
                                        desc
                                    }
                                },
                                track_count: item.content.data.attributes.as_ref().and_then(
                                    |attrs| {
                                        attrs
                                            .iter()
                                            .find(|attr| attr.key == "track_count")
                                            .and_then(|attr| attr.value.parse().ok())
                                    },
                                ),
                                owner: PublicUser {
                                    id: Arc::from(""),
                                    display_name: Arc::from(
                                        item.content
                                            .data
                                            .owner_v2
                                            .as_ref()
                                            .map(|owner| owner.data.name.as_str())
                                            .unwrap_or_default(),
                                    ),
                                },
                                collaborative: false,
                            });
                        }
                        DataTypename::Artist => artist.push_back(Artist {
                            id: id.into(),
                            name: Arc::from(
                                item.content
                                    .data
                                    .profile
                                    .as_ref()
                                    .map(|p| p.name.clone())
                                    .unwrap_or_default(),
                            ),
                            images: item.content.data.visuals.as_ref().map_or_else(
                                Vector::new,
                                |images| {
                                    images
                                        .avatar_image
                                        .sources
                                        .iter()
                                        .map(|img| data::utils::Image {
                                            url: Arc::from(img.url.as_str()),
                                            width: None,
                                            height: None,
                                        })
                                        .collect()
                                },
                            ),
                        }),
                        DataTypename::Album => album.push_back(Arc::new(Album {
                            id: id.into(),
                            name: Arc::from(item.content.data.name.clone().unwrap_or_default()),
                            album_type: AlbumType::Album,
                            images: item.content.data.cover_art.as_ref().map_or_else(
                                Vector::new,
                                |images| {
                                    images
                                        .sources
                                        .iter()
                                        .map(|src| data::utils::Image {
                                            url: Arc::from(src.url.clone()),
                                            width: None,
                                            height: None,
                                        })
                                        .collect()
                                },
                            ),
                            artists: item.content.data.artists.as_ref().map_or_else(
                                Vector::new,
                                |artists| {
                                    artists
                                        .items
                                        .iter()
                                        .map(|artist| ArtistLink {
                                            id: Arc::from(
                                                artist
                                                    .uri
                                                    .split(':')
                                                    .next_back()
                                                    .unwrap_or("")
                                                    .to_string(),
                                            ),
                                            name: Arc::from(artist.profile.name.clone()),
                                        })
                                        .collect()
                                },
                            ),
                            copyrights: Vector::new(),
                            tracks: Vector::new(),
                            release_date: None,
                            release_date_precision: None,
                        })),
                        DataTypename::Podcast => {}
                        // For section items we don't cover yet
                        DataTypename::NotFound => {}
                    }
                });
            });

        Ok(MixedView {
            title,
            playlists: playlist,
            artists: artist,
            albums: album,
        })
    }
}

static GLOBAL_WEBAPI: OnceLock<Arc<WebApi>> = OnceLock::new();

/// Global instance.
impl WebApi {
    pub fn install_as_global(self) {
        GLOBAL_WEBAPI
            .set(Arc::new(self))
            .map_err(|_| "Cannot install more than once")
            .unwrap()
    }

    pub fn global() -> Arc<Self> {
        GLOBAL_WEBAPI.get().unwrap().clone()
    }
}

/// User endpoints.
impl WebApi {
    // https://developer.spotify.com/documentation/web-api/reference/get-users-profile
    pub fn get_user_profile(&self) -> Result<UserProfile, Error> {
        let result = self.load(&RequestBuilder::new("v1/me".to_string(), Method::Get, None))?;
        Ok(result)
    }

    // https://developer.spotify.com/documentation/web-api/reference/get-users-top-artists-and-tracks
    pub fn get_user_top_tracks(&self) -> Result<Vector<Arc<Track>>, Error> {
        let request = &RequestBuilder::new("v1/me/top/tracks".to_string(), Method::Get, None)
            .query("market", "from_token");
        let result: Vector<Arc<Track>> = self.load_some_pages(request, 30)?;

        Ok(result)
    }

    pub fn get_user_top_artist(&self) -> Result<Vector<Artist>, Error> {
        #[derive(Clone, Deserialize)]
        #[allow(dead_code)]
        struct Artists {
            artists: Artist,
        }
        let request = &RequestBuilder::new("v1/me/top/artists", Method::Get, None);

        Ok(self
            .load_some_pages(request, 10)?
            .into_iter()
            .map(|item: Artist| item)
            .collect())
    }
}

/// Persisted-query hashes for the pathfinder discography operations, extracted
/// from the web player bundle.  Albums, singles and compilations all share one
/// document (selected by `operationName`); appears-on is a separate one.
const DISCOGRAPHY_HASH: &str = "5e07d323febb57b4a56a42abbf781490e58764aa45feb6e3dc0591564fc56599";
const APPEARS_ON_HASH: &str = "9a4bb7a20d6720fe52d7b47bc001cfa91940ddf5e7113761460b4a288d18a4c1";

// Shape of the `queryArtistDiscography*` / `queryArtistAppearsOn` responses.
// Each operation populates a different field, so all are optional and the
// caller selects the one it wants.
#[derive(Deserialize)]
struct DiscographyResponse {
    data: DiscographyData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscographyData {
    artist_union: DiscographyUnion,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscographyUnion {
    #[serde(default)]
    discography: Discography,
    #[serde(default)]
    related_content: RelatedContent,
}

#[derive(Default, Deserialize)]
struct Discography {
    #[serde(default)]
    albums: Option<DiscographySection>,
    #[serde(default)]
    singles: Option<DiscographySection>,
    #[serde(default)]
    compilations: Option<DiscographySection>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RelatedContent {
    #[serde(default)]
    appears_on: Option<DiscographySection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiscographySection {
    #[serde(default)]
    total_count: i64,
    #[serde(default)]
    items: Vec<ReleaseHolder>,
}

#[derive(Deserialize)]
struct ReleaseHolder {
    releases: Releases,
}

#[derive(Deserialize)]
struct Releases {
    #[serde(default)]
    items: Vec<Release>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Release {
    id: Arc<str>,
    name: Arc<str>,
    #[serde(default)]
    cover_art: CoverArt,
    #[serde(default)]
    date: Option<ReleaseDate>,
    #[serde(rename = "type", default)]
    release_type: Option<String>,
    #[serde(default)]
    artists: ReleaseArtists,
}

#[derive(Default, Deserialize)]
struct CoverArt {
    #[serde(default)]
    sources: Vector<Image>,
}

#[derive(Deserialize)]
struct ReleaseDate {
    #[serde(default)]
    year: Option<i32>,
    #[serde(default)]
    month: Option<u8>,
    #[serde(default)]
    day: Option<u8>,
    #[serde(default)]
    precision: Option<String>,
}

#[derive(Default, Deserialize)]
struct ReleaseArtists {
    #[serde(default)]
    items: Vec<ReleaseArtist>,
}

impl ReleaseArtists {
    fn to_links(&self) -> Vector<ArtistLink> {
        self.items
            .iter()
            .map(|artist| ArtistLink {
                id: uri_id(&artist.uri),
                name: artist.profile.name.clone(),
            })
            .collect()
    }
}

/// The bare ID at the end of a `spotify:kind:id` URI.
fn uri_id(uri: &str) -> Arc<str> {
    uri.rsplit(':').next().unwrap_or_default().into()
}

#[derive(Deserialize)]
struct ReleaseArtist {
    uri: String,
    profile: ReleaseArtistProfile,
}

#[derive(Deserialize)]
struct ReleaseArtistProfile {
    name: Arc<str>,
}

impl Release {
    fn to_album(&self, default_type: AlbumType) -> Album {
        let album_type = match self.release_type.as_deref() {
            Some("ALBUM") => AlbumType::Album,
            Some("SINGLE") => AlbumType::Single,
            Some("COMPILATION") => AlbumType::Compilation,
            _ => default_type,
        };
        let (release_date, release_date_precision) = self
            .date
            .as_ref()
            .map(ReleaseDate::to_date)
            .unwrap_or((None, None));

        Album {
            id: self.id.clone(),
            name: self.name.clone(),
            album_type,
            images: self.cover_art.sources.clone(),
            artists: self.artists.to_links(),
            copyrights: Vector::new(),
            tracks: Vector::new(),
            release_date,
            release_date_precision,
        }
    }
}

impl ReleaseDate {
    fn to_date(&self) -> (Option<Date>, Option<DatePrecision>) {
        let precision = match self.precision.as_deref() {
            Some("DAY") => Some(DatePrecision::Day),
            Some("MONTH") => Some(DatePrecision::Month),
            Some("YEAR") => Some(DatePrecision::Year),
            _ => None,
        };
        // Only the year is required; month/day default to 1 so we can still form
        // a valid `Date` even when precision is coarser than a full day.
        let date = self.year.and_then(|year| {
            let month = self
                .month
                .and_then(|month| Month::try_from(month).ok())
                .unwrap_or(Month::January);
            let day = self.day.filter(|day| *day >= 1).unwrap_or(1);
            Date::from_calendar_date(year, month, day).ok()
        });
        (date, precision)
    }
}

/// The cache bucket holding whole `queryArtistOverview` responses.
const ARTIST_OVERVIEW: &str = "artist-overview-v2";

/// Artist endpoints.
impl WebApi {
    // https://developer.spotify.com/documentation/web-api/reference/get-artist/
    pub fn get_artist(&self, id: &str) -> Result<Artist, Error> {
        let request = &RequestBuilder::new(format!("v1/artists/{id}"), Method::Get, None);
        let result = self.load_cached(request, "artist", id)?;
        Ok(result.data)
    }

    // Albums, singles, compilations and appears-on each come from a separate
    // pathfinder discography operation on `api-partner.spotify.com`, paginated
    // independently.
    pub fn get_artist_albums(&self, id: &str) -> Result<ArtistAlbums, Error> {
        Ok(ArtistAlbums {
            albums: self.artist_releases(
                id,
                "queryArtistDiscographyAlbums",
                DISCOGRAPHY_HASH,
                true,
                AlbumType::Album,
                |union| union.discography.albums.as_ref(),
            )?,
            singles: self.artist_releases(
                id,
                "queryArtistDiscographySingles",
                DISCOGRAPHY_HASH,
                true,
                AlbumType::Single,
                |union| union.discography.singles.as_ref(),
            )?,
            compilations: self.artist_releases(
                id,
                "queryArtistDiscographyCompilations",
                DISCOGRAPHY_HASH,
                true,
                AlbumType::Compilation,
                |union| union.discography.compilations.as_ref(),
            )?,
            appears_on: self.artist_releases(
                id,
                "queryArtistAppearsOn",
                APPEARS_ON_HASH,
                false,
                AlbumType::Album,
                |union| union.related_content.appears_on.as_ref(),
            )?,
        })
    }

    /// Fetch one discography section, paging until `totalCount` is exhausted.
    /// `select` picks the section out of the response, `default_type` fills in
    /// releases that omit their `type`, and `order` sends `DATE_DESC` (which the
    /// appears-on operation rejects).
    fn artist_releases(
        &self,
        id: &str,
        operation: &str,
        hash: &str,
        order: bool,
        default_type: AlbumType,
        select: impl Fn(&DiscographyUnion) -> Option<&DiscographySection>,
    ) -> Result<Vector<Arc<Album>>, Error> {
        const PAGE: usize = 50;

        let mut releases = Vector::new();
        let mut offset = 0;
        loop {
            let mut variables = json!({
                "uri": format!("spotify:artist:{id}"),
                "offset": offset,
                "limit": PAGE,
            });
            if order {
                variables["order"] = json!("DATE_DESC");
            }
            let json = json!({
                "operationName": operation,
                "variables": variables,
                "extensions": {
                    "persistedQuery": { "version": 1, "sha256Hash": hash }
                },
            });
            let request =
                &RequestBuilder::new("pathfinder/v2/query".to_string(), Method::Post, Some(json))
                    .set_base_uri("api-partner.spotify.com")
                    .header("User-Agent", Self::user_agent())
                    .partner_auth();

            let response: DiscographyResponse = self.load(request)?;
            let union = response.data.artist_union;
            let Some(section) = select(&union) else {
                break;
            };

            for holder in &section.items {
                if let Some(release) = holder.releases.items.first() {
                    releases.push_back(Arc::new(release.to_album(default_type.clone())));
                }
            }

            offset += PAGE;
            if section.items.is_empty() || offset >= section.total_count.max(0) as usize {
                break;
            }
        }
        Ok(releases)
    }

    // Artist bio, stats, image, external links and related artists, from the
    // pathfinder GraphQL `queryArtistOverview` operation.  One response feeds
    // the whole artist page, so it is fetched, cached and parsed as one.
    pub fn get_artist_overview(&self, id: &str) -> Result<Cached<ArtistOverview>, Error> {
        #[derive(Clone, Deserialize)]
        struct Welcome {
            data: WelcomeData,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct WelcomeData {
            artist_union: ArtistUnion,
        }
        // Sparse artists (no monthly listeners yet) omit `profile`, `stats`,
        // `visuals` and `relatedContent` entirely, so every branch must
        // tolerate their absence.
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ArtistUnion {
            profile: Option<Profile>,
            stats: Option<Stats>,
            visuals: Option<Visuals>,
            related_content: Option<RelatedContent>,
            discography: Option<Discography>,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Discography {
            top_tracks: Option<TopTracks>,
        }
        #[derive(Clone, Deserialize)]
        struct TopTracks {
            #[serde(default)]
            items: Vec<TopTrack>,
        }
        #[derive(Clone, Deserialize)]
        struct TopTrack {
            track: Option<PfTrack>,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PfTrack {
            uri: String,
            name: Arc<str>,
            duration: Option<PfDuration>,
            content_rating: Option<PfRating>,
            album_of_track: Option<PfAlbum>,
            artists: Option<PfArtists>,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PfDuration {
            total_milliseconds: u64,
        }
        #[derive(Clone, Deserialize)]
        struct PfRating {
            label: Option<String>,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct PfAlbum {
            uri: String,
            name: Arc<str>,
            cover_art: Option<AvatarImage>,
        }
        #[derive(Clone, Deserialize)]
        struct PfArtists {
            #[serde(default)]
            items: Vec<PfArtist>,
        }
        #[derive(Clone, Deserialize)]
        struct PfArtist {
            uri: String,
            profile: RelatedProfile,
        }
        #[derive(Clone, Default, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Profile {
            biography: Option<Biography>,
        }
        #[derive(Clone, Deserialize)]
        struct Biography {
            text: Option<String>,
        }
        // Individual counters can also be null even when `stats` is present.
        #[derive(Clone, Default, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Stats {
            followers: Option<i64>,
            monthly_listeners: Option<i64>,
            world_rank: Option<i64>,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Visuals {
            avatar_image: Option<AvatarImage>,
        }
        #[derive(Clone, Deserialize)]
        struct AvatarImage {
            #[serde(default)]
            sources: Vector<Image>,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RelatedContent {
            #[serde(default)]
            related_artists: RelatedArtists,
        }
        #[derive(Clone, Default, Deserialize)]
        struct RelatedArtists {
            #[serde(default)]
            items: Vector<RelatedArtist>,
        }
        // Related artists carry the same `visuals` shape as the artist itself.
        #[derive(Clone, Deserialize)]
        struct RelatedArtist {
            id: Arc<str>,
            profile: RelatedProfile,
            visuals: Option<Visuals>,
        }
        #[derive(Clone, Deserialize)]
        struct RelatedProfile {
            name: Arc<str>,
        }

        let request = &Self::artist_overview_request(id);
        // The cache has no versioning, so the bucket name is effectively the
        // schema version: changing the shape parsed here needs a new one.
        let result: Cached<Welcome> = self.load_cached(request, ARTIST_OVERVIEW, id)?;
        Ok(result.map(|welcome| {
            let union = welcome.data.artist_union;

            let main_image = union
                .visuals
                .and_then(|visuals| visuals.avatar_image)
                .and_then(|image| image.sources.into_iter().next())
                .map(|source| source.url)
                .unwrap_or_else(|| Arc::from(""));

            let profile = union.profile.unwrap_or_default();
            let stats = union.stats.unwrap_or_default();

            let bio = profile
                .biography
                .and_then(|biography| biography.text)
                .map(|text| {
                    let sanitized = sanitize_str(&DEFAULT, &text).unwrap_or_default();
                    sanitized.replace("&amp;", "&")
                })
                .unwrap_or_default();

            let related = union
                .related_content
                .map(|content| content.related_artists.items)
                .unwrap_or_default()
                .into_iter()
                .map(|artist| Artist {
                    id: artist.id,
                    name: artist.profile.name,
                    images: artist
                        .visuals
                        .and_then(|visuals| visuals.avatar_image)
                        .map(|image| image.sources)
                        .unwrap_or_default(),
                })
                .collect();

            let id_of =
                |uri: &str| -> Arc<str> { uri.rsplit(':').next().unwrap_or_default().into() };
            let top_tracks = union
                .discography
                .and_then(|discography| discography.top_tracks)
                .map(|top| top.items)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|item| item.track)
                .filter_map(|track| {
                    let id = TrackId::try_from(id_of(&track.uri).to_string()).ok()?;
                    Some(Arc::new(Track {
                        id,
                        name: track.name,
                        album: track.album_of_track.map(|album| AlbumLink {
                            id: id_of(&album.uri),
                            name: album.name,
                            images: album.cover_art.map(|art| art.sources).unwrap_or_default(),
                        }),
                        artists: track
                            .artists
                            .map(|artists| artists.items)
                            .unwrap_or_default()
                            .into_iter()
                            .map(|artist| ArtistLink {
                                id: id_of(&artist.uri),
                                name: artist.profile.name,
                            })
                            .collect(),
                        duration: Duration::from_millis(
                            track.duration.map_or(0, |d| d.total_milliseconds),
                        ),
                        track_number: 0,
                        explicit: track
                            .content_rating
                            .and_then(|rating| rating.label)
                            .is_some_and(|label| label == "EXPLICIT"),
                        is_local: false,
                        local_path: None,
                        is_playable: Some(true),
                        track_pos: 0,
                    }))
                })
                .collect();

            ArtistOverview {
                top_tracks,
                info: ArtistInfo {
                    main_image,
                    stats: ArtistStats {
                        followers: stats.followers.unwrap_or(0),
                        monthly_listeners: stats.monthly_listeners.unwrap_or(0),
                        world_rank: stats.world_rank.unwrap_or(0),
                    },
                    bio,
                },
                related,
            }
        }))
    }
}

/// Album endpoints.
impl WebApi {
    // https://developer.spotify.com/documentation/web-api/reference/get-an-album/
    pub fn get_album(&self, id: &str) -> Result<Cached<Arc<Album>>, Error> {
        let request = &RequestBuilder::new(format!("v1/albums/{id}"), Method::Get, None)
            .query("market", "from_token");
        let mut result: Cached<Arc<Album>> = self.load_cached(request, "album", id)?;
        // The album carries only its first 50 songs; long ones have the rest on their own.
        let have = result.data.tracks.len();
        if have >= 50 {
            let rest = RequestBuilder::new(format!("v1/albums/{id}/tracks"), Method::Get, None)
                .query("market", "from_token");
            let mut more = Vector::new();
            let loaded = self.for_pages(&rest, have, |page: Page<Arc<Track>>| {
                more.append(page.items);
                Ok(())
            });
            match loaded {
                Ok(()) => Arc::make_mut(&mut result.data).tracks.append(more),
                Err(err) => log::warn!("cannot load the rest of album {id}: {err}"),
            }
        }
        Ok(result)
    }
}

/// Track endpoints.
impl WebApi {
    // https://developer.spotify.com/documentation/web-api/reference/get-track
    pub fn get_track(&self, id: &str) -> Result<Arc<Track>, Error> {
        let request = &RequestBuilder::new(format!("v1/tracks/{id}"), Method::Get, None)
            .query("market", "from_token");
        self.load(request)
    }

    /// The pathfinder `queryArtistOverview` request; its response is cached whole under
    /// [`ARTIST_OVERVIEW`] and read by the artist page and by Dynamic Lyrics.
    fn artist_overview_request(id: &str) -> RequestBuilder {
        let json = json!({
            "extensions": {
                "persistedQuery": {
                    "version": 1,
                    "sha256Hash": "1ac33ddab5d39a3a9c27802774e6d78b9405cc188c6f75aed007df2a32737c72"
                }
            },
            "operationName": "queryArtistOverview",
            "variables": {
                "locale": "",
                "uri": format!("spotify:artist:{id}"),
            },
        });
        RequestBuilder::new("pathfinder/v2/query".to_string(), Method::Post, Some(json))
            .set_base_uri("api-partner.spotify.com")
            .header("User-Agent", Self::user_agent())
            // `api-partner` rejects the Web API OAuth token with a 403; it
            // needs the first-party Login5 bearer + client-token.
            .partner_auth()
    }

    pub fn get_track_lyrics(&self, track_id: String) -> Result<TrackLyrics, Error> {
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            return crate::demo::lyrics(&track_id)
                .ok_or_else(|| Error::WebApiError("No lyrics".into()));
        }
        #[derive(Default, Debug, Clone, PartialEq, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Root {
            pub lyrics: TrackLyrics,
        }

        let request = &RequestBuilder::new(
            format!("color-lyrics/v2/track/{track_id}"),
            Method::Get,
            None,
        )
        .set_base_uri("spclient.wg.spotify.com")
        .partner_auth()
        .query("format", "json")
        .query("vocalRemoval", "false")
        .query("market", "from_token")
        .header("app-platform", "WebPlayer");

        let lyrics: Cached<Root> = self.load_cached(request, "lyrics", &track_id)?;
        Ok(lyrics.data.lyrics)
    }
}

/// What Dynamic Lyrics asks of Spotify besides the lyrics.
impl WebApi {
    /// Spotify's analysis of a recording (its beats, bars, sections and loudness) as the raw
    /// JSON: from the client service, else from the Web API.
    pub fn get_audio_analysis(&self, track_id: &str) -> Result<Vec<u8>, Error> {
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            return Err(Error::WebApiError("No audio analysis in the demo".into()));
        }
        let spclient = RequestBuilder::new(
            format!("audio-attributes/v1/audio-analysis/{track_id}"),
            Method::Get,
            None,
        )
        .set_base_uri("spclient.wg.spotify.com")
        .partner_auth()
        .query("format", "json");
        match self.load_raw(&spclient) {
            Ok(bytes) => Ok(bytes),
            Err(first) => {
                let web =
                    RequestBuilder::new(format!("v1/audio-analysis/{track_id}"), Method::Get, None);
                self.load_raw(&web).map_err(|second| {
                    Error::WebApiError(format!("client service: {first}; Web API: {second}"))
                })
            }
        }
    }

    /// An artist's genres, as Spotify names them. Read from the same cached response as
    /// [`Self::get_artist`]; asked with the first-party token when the Web API one fails.
    pub fn get_artist_genres(&self, id: &str) -> Result<Vec<String>, Error> {
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            return Ok(Vec::new());
        }
        #[derive(Clone, Deserialize)]
        struct Genres {
            #[serde(default)]
            genres: Vec<String>,
        }
        let request = RequestBuilder::new(format!("v1/artists/{id}"), Method::Get, None);
        let result: Result<Cached<Genres>, Error> = self.load_cached(&request, "artist", id);
        match result {
            Ok(found) => Ok(found.data.genres),
            Err(_) => {
                let found: Cached<Genres> =
                    self.load_cached(&request.partner_auth(), "artist", id)?;
                Ok(found.data.genres)
            }
        }
    }

    /// Pictures of an artist, best first: their portrait, then their page's header and gallery,
    /// each at its largest size.
    pub fn get_artist_photos(&self, id: &str) -> Result<Vec<Arc<str>>, Error> {
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            return Ok(Vec::new());
        }
        #[derive(Clone, Deserialize)]
        struct Welcome {
            data: WelcomeData,
        }
        #[derive(Clone, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct WelcomeData {
            artist_union: ArtistUnion,
        }
        #[derive(Clone, Deserialize)]
        struct ArtistUnion {
            visuals: Option<Visuals>,
        }
        #[derive(Clone, Default, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Visuals {
            avatar_image: Option<Sources>,
            header_image: Option<Sources>,
            gallery: Option<Gallery>,
        }
        #[derive(Clone, Default, Deserialize)]
        struct Gallery {
            #[serde(default)]
            items: Vec<Sources>,
        }
        #[derive(Clone, Default, Deserialize)]
        struct Sources {
            #[serde(default)]
            sources: Vec<Image>,
        }
        fn largest(sources: &Sources) -> Option<Arc<str>> {
            sources
                .sources
                .iter()
                .max_by_key(|image| image.width.unwrap_or(0) * image.height.unwrap_or(1).max(1))
                .map(|image| image.url.clone())
        }
        let request = Self::artist_overview_request(id);
        let result: Cached<Welcome> = self.load_cached(&request, ARTIST_OVERVIEW, id)?;
        let visuals = result.data.data.artist_union.visuals.unwrap_or_default();
        let mut urls: Vec<Arc<str>> = Vec::new();
        let gallery = visuals.gallery.unwrap_or_default();
        let found = visuals
            .avatar_image
            .iter()
            .chain(visuals.header_image.iter())
            .chain(gallery.items.iter())
            .filter_map(largest);
        for url in found {
            if !urls.contains(&url) {
                urls.push(url);
            }
        }
        Ok(urls)
    }

    /// The body of a response, uncached.
    fn load_raw(&self, request: &RequestBuilder) -> Result<Vec<u8>, Error> {
        let response = self.with_retry(request)?;
        let mut body = Vec::new();
        response.into_body().into_reader().read_to_end(&mut body)?;
        Ok(body)
    }
}

/// Library endpoints.
impl WebApi {
    // https://developer.spotify.com/documentation/web-api/reference/get-users-saved-albums/
    pub fn get_saved_albums(&self) -> Result<Vector<Arc<Album>>, Error> {
        #[derive(Clone, Deserialize)]
        struct SavedAlbum {
            album: Arc<Album>,
        }

        let request =
            &RequestBuilder::new("v1/me/albums", Method::Get, None).query("market", "from_token");

        Ok(self
            .load_all_pages(request)?
            .into_iter()
            .map(|item: SavedAlbum| item.album)
            .collect())
    }

    pub fn save_album(&self, id: &str) -> Result<(), Error> {
        self.change_library(true, "album", id)
    }

    pub fn unsave_album(&self, id: &str) -> Result<(), Error> {
        self.change_library(false, "album", id)
    }

    // https://developer.spotify.com/documentation/web-api/reference/get-users-saved-tracks/
    pub fn get_saved_tracks(&self) -> Result<Vector<Arc<Track>>, Error> {
        #[derive(Clone, Deserialize)]
        struct SavedTrack {
            track: Arc<Track>,
        }
        let request =
            &RequestBuilder::new("v1/me/tracks", Method::Get, None).query("market", "from_token");
        Ok(self
            .load_all_pages(request)?
            .into_iter()
            .map(|item: SavedTrack| item.track)
            .collect())
    }

    pub fn save_track(&self, id: &str) -> Result<(), Error> {
        self.change_library(true, "track", id)
    }

    pub fn unsave_track(&self, id: &str) -> Result<(), Error> {
        self.change_library(false, "track", id)
    }

    /// Saves (or removes) one item in the user's library. Spotify has moved these calls
    /// around: one `/me/library` call that takes URIs, in the query or in the body, and the
    /// older calls per kind that take ids. Each form is tried in turn, starting with the one
    /// that last worked, and every refusal is logged with Spotify's reason.
    fn change_library(&self, save: bool, kind: &str, id: &str) -> Result<(), Error> {
        let uri = format!("spotify:{kind}:{id}");
        let old = match kind {
            "track" => Some("v1/me/tracks"),
            "album" => Some("v1/me/albums"),
            _ => None,
        };
        let forms: [(&str, Option<serde_json::Value>, Option<(&str, &str)>); 4] = [
            ("v1/me/library", None, Some(("uris", uri.as_str()))),
            ("v1/me/library", Some(json!({ "uris": [uri] })), None),
            (old.unwrap_or(""), None, Some(("ids", id))),
            (old.unwrap_or(""), Some(json!({ "ids": [id] })), None),
        ];
        let first = self.library_form.load(Ordering::Relaxed).min(forms.len() - 1);
        let mut last = Error::WebApiStatus(400);
        for k in (0..forms.len()).map(|k| (first + k) % forms.len()) {
            let (path, body, query) = &forms[k];
            if path.is_empty() {
                continue;
            }
            match self.library_call(save, path, body.clone(), *query) {
                Ok(()) => {
                    self.library_form.store(k, Ordering::Relaxed);
                    return Ok(());
                }
                // Signed out, asked to wait or turned away: another form won't help.
                Err(err @ Error::Barred(_)) => return Err(err),
                Err(err) if matches!(err.status(), Some(401 | 429)) => return Err(err),
                Err(err) => last = err,
            }
        }
        log::warn!("Spotify would not {} {uri}: {last}", if save { "save" } else { "remove" });
        Err(last)
    }

    fn library_call(
        &self,
        save: bool,
        path: &str,
        body: Option<serde_json::Value>,
        query: Option<(&str, &str)>,
    ) -> Result<(), Error> {
        let until = *self.cooldown.lock();
        if until.is_some_and(|t| t > std::time::Instant::now()) {
            return Err(Error::WebApiStatus(429));
        }
        let mut url = format!("https://api.spotify.com/{path}");
        if let Some((key, value)) = query {
            url.push_str(&format!("?{key}={value}"));
        }
        let auth = format!("Bearer {}", self.access_token()?);
        let body = body.unwrap_or_else(|| json!({}));
        let response = if save {
            self.agent.put(&url).header("Authorization", &auth).send_json(&body)
        } else {
            self.agent
                .delete(&url)
                .header("Authorization", &auth)
                .force_send_body()
                .send_json(&body)
        };
        let mut response = response.map_err(|err| Error::WebApiError(err.to_string()))?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let text = response.body_mut().read_to_string().unwrap_or_default();
        let what = format!(
            "library {} {path} ({})",
            if save { "PUT" } else { "DELETE" },
            if query.is_some() { "query" } else { "body" },
        );
        if let Some(barred) = self.turned_down(&what, status, &text) {
            return Err(Error::Barred(barred));
        }
        Err(match refusal(&text) {
            Some(reason) => Error::Refused(status, reason),
            None => Error::WebApiStatus(status),
        })
    }
}

/// View endpoints.
impl WebApi {
    /// Country (from the session) and IANA time zone for the home sections.
    fn get_user_info(&self) -> (String, String) {
        let country = self
            .session
            .lock()
            .as_ref()
            .and_then(|session| session.connected().ok()?.get_country_code())
            .unwrap_or_else(|| "US".to_string());
        let time_zone = iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".to_string());
        (country, time_zone)
    }

    pub fn get_section(&self, section_uri: &str) -> Result<MixedView, Error> {
        let (country, time_zone) = self.get_user_info();
        let access_token = self.access_token()?;

        let json = json!({
            "extensions": {
                "persistedQuery": {
                    "version": 1,
                    "sha256Hash": "eb3fba2d388cf4fc4d696b1757a58584e9538a3b515ea742e9cc9465807340be"
                }
            },
            "operationName": "homeSection",
            "variables":  {
                "sectionItemsLimit": 20,
                "sectionItemsOffset": 0,
                "sp_t": access_token,
                "timeZone": time_zone,
                "country": country,
                "uri": section_uri
            },
        });

        let request =
            &RequestBuilder::new("pathfinder/v2/query".to_string(), Method::Post, Some(json))
                .set_base_uri("api-partner.spotify.com")
                .header("User-Agent", Self::user_agent())
                .partner_auth();

        // Extract the playlists
        self.load_and_return_home_section(request)
    }
}

// `fetchPlaylist` response.  Spotify-generated playlists leave many fields
// unset, so everything the UI can do without is optional.
#[derive(Deserialize)]
struct FetchPlaylistResponse {
    data: FetchPlaylistData,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FetchPlaylistData {
    playlist_v2: PartnerPlaylist,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartnerPlaylist {
    uri: String,
    #[serde(default)]
    name: Arc<str>,
    description: Option<String>,
    #[serde(default)]
    images: PartnerImages,
    owner_v2: Option<PartnerOwner>,
    #[serde(default)]
    collaborative: bool,
    #[serde(default)]
    content: PartnerContent,
}

#[derive(Default, Deserialize)]
struct PartnerImages {
    #[serde(default)]
    items: Vec<CoverArt>,
}

#[derive(Deserialize)]
struct PartnerOwner {
    data: PartnerOwnerData,
}

#[derive(Deserialize)]
struct PartnerOwnerData {
    #[serde(default)]
    username: Arc<str>,
    #[serde(default)]
    name: Arc<str>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartnerContent {
    #[serde(default)]
    total_count: usize,
    #[serde(default)]
    items: Vec<PartnerContentItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartnerContentItem {
    item_v2: Option<PartnerItem>,
}

// Episodes and local files fall into `Unsupported` instead of failing the page.
#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum PartnerItem {
    #[serde(rename = "TrackResponseWrapper")]
    Track { data: Box<PartnerTrack> },
    #[serde(other)]
    Unsupported,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartnerTrack {
    uri: String,
    #[serde(default)]
    name: Arc<str>,
    track_duration: Option<PartnerDuration>,
    album_of_track: Option<PartnerAlbum>,
    #[serde(default)]
    artists: ReleaseArtists,
    #[serde(default)]
    track_number: usize,
    playability: Option<PartnerPlayability>,
    content_rating: Option<PartnerContentRating>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartnerDuration {
    total_milliseconds: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PartnerAlbum {
    uri: String,
    #[serde(default)]
    name: Arc<str>,
    #[serde(default)]
    cover_art: CoverArt,
}

#[derive(Deserialize)]
struct PartnerPlayability {
    #[serde(default)]
    playable: bool,
}

#[derive(Deserialize)]
struct PartnerContentRating {
    #[serde(default)]
    label: String,
}

impl PartnerPlaylist {
    fn to_playlist(&self) -> Playlist {
        Playlist {
            id: uri_id(&self.uri),
            name: self.name.clone(),
            images: Some(
                self.images
                    .items
                    .iter()
                    .flat_map(|image| image.sources.iter().cloned())
                    .collect(),
            ),
            description: sanitize_html_string(self.description.as_deref().unwrap_or_default()),
            track_count: Some(self.content.total_count),
            owner: self.owner_v2.as_ref().map_or_else(
                || PublicUser {
                    id: "".into(),
                    display_name: "".into(),
                },
                |owner| PublicUser {
                    id: owner.data.username.clone(),
                    display_name: owner.data.name.clone(),
                },
            ),
            collaborative: self.collaborative,
        }
    }
}

impl PartnerTrack {
    fn to_track(&self, track_pos: usize) -> Option<Track> {
        Some(Track {
            id: TrackId::try_from(uri_id(&self.uri).to_string()).ok()?,
            name: self.name.clone(),
            album: self.album_of_track.as_ref().map(|album| AlbumLink {
                id: uri_id(&album.uri),
                name: album.name.clone(),
                images: album.cover_art.sources.clone(),
            }),
            artists: self.artists.to_links(),
            duration: Duration::from_millis(
                self.track_duration
                    .as_ref()
                    .map_or(0, |d| d.total_milliseconds),
            ),
            track_number: self.track_number,
            explicit: self
                .content_rating
                .as_ref()
                .is_some_and(|rating| rating.label != "NONE"),
            is_local: false,
            local_path: None,
            is_playable: self.playability.as_ref().map(|p| p.playable),
            track_pos,
        })
    }
}

/// Playlist endpoints.
impl WebApi {
    /// Read one page of a playlist through pathfinder.  Development-mode apps
    /// get a 404 for Spotify-generated playlists and a 403 for other users'
    /// playlists on the Web API, but pathfinder serves both.
    fn fetch_playlist(
        &self,
        id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<PartnerPlaylist, Error> {
        let json = json!({
            "operationName": "fetchPlaylist",
            "variables": {
                "uri": format!("spotify:playlist:{id}"),
                "offset": offset,
                "limit": limit,
            },
            "extensions": {
                "persistedQuery": {
                    "version": 1,
                    "sha256Hash": "73a3b3470804983e4d55d83cd6cc99715019228fd999d51429cc69473a18789d"
                }
            },
        });
        let request =
            &RequestBuilder::new("pathfinder/v2/query".to_string(), Method::Post, Some(json))
                .set_base_uri("api-partner.spotify.com")
                .header("User-Agent", Self::user_agent())
                .partner_auth();
        let response: FetchPlaylistResponse = self.load(request)?;
        Ok(response.data.playlist_v2)
    }

    fn fetch_playlist_tracks(&self, id: &str) -> Result<Vector<Arc<Track>>, Error> {
        const PAGE: usize = 100;

        let mut tracks = Vector::new();
        let mut offset = 0;
        loop {
            let playlist = self.fetch_playlist(id, offset, PAGE)?;
            for item in &playlist.content.items {
                if let Some(PartnerItem::Track { data }) = &item.item_v2 {
                    tracks.extend(data.to_track(tracks.len()).map(Arc::new));
                }
            }
            offset += PAGE;
            if playlist.content.items.is_empty()
                || offset >= playlist.content.total_count.min(self.list_cap())
            {
                break Ok(tracks);
            }
        }
    }

    // https://developer.spotify.com/documentation/web-api/reference/get-a-list-of-current-users-playlists
    pub fn get_playlists(&self) -> Result<Vector<Playlist>, Error> {
        let request = &RequestBuilder::new("v1/me/playlists", Method::Get, None);
        let result: Vector<Playlist> = self.load_all_pages(request)?;
        Ok(result)
    }

    pub fn follow_playlist(&self, id: &str) -> Result<(), Error> {
        self.change_library(true, "playlist", id)
    }

    pub fn unfollow_playlist(&self, id: &str) -> Result<(), Error> {
        self.change_library(false, "playlist", id)
    }

    // https://developer.spotify.com/documentation/web-api/reference/get-playlist
    pub fn get_playlist(&self, id: &str) -> Result<Playlist, Error> {
        let request = &RequestBuilder::new(format!("v1/playlists/{id}"), Method::Get, None);
        match self.load(request) {
            Err(err) if matches!(err.status(), Some(403 | 404)) => {
                Ok(self.fetch_playlist(id, 0, 1)?.to_playlist())
            }
            result => result,
        }
    }

    // https://developer.spotify.com/documentation/web-api/reference/get-playlist-items
    pub fn get_playlist_tracks(&self, id: &str) -> Result<Vector<Arc<Track>>, Error> {
        #[derive(Clone, Deserialize)]
        struct PlaylistItem {
            #[serde(default)]
            item: Option<OptionalTrack>,
            #[serde(default)]
            track: Option<OptionalTrack>,
        }

        // Spotify API likes to return _really_ bogus data for local tracks. Much better
        // would be to ignore parsing this completely if `is_local` is true, but this
        // will do as well.
        #[derive(Clone, Deserialize)]
        #[serde(untagged)]
        enum OptionalTrack {
            Track(Arc<Track>),
            Json(serde_json::Value),
        }

        let request = &RequestBuilder::new(format!("v1/playlists/{id}/items"), Method::Get, None)
            .query("market", "from_token")
            .query("additional_types", "track");

        let result: Vector<PlaylistItem> = match self.load_all_pages(request) {
            Err(err) if matches!(err.status(), Some(403 | 404)) => {
                return self.fetch_playlist_tracks(id)
            }
            result => result?,
        };

        let local_track_manager = self.local_track_manager.lock();

        Ok(result
            .into_iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let track_source = item.item.or(item.track);
                let mut track = match track_source {
                    Some(OptionalTrack::Track(track)) => track,
                    Some(OptionalTrack::Json(json)) => {
                        local_track_manager.find_local_track(json)?
                    }
                    None => return None,
                };
                Arc::make_mut(&mut track).track_pos = index;
                Some(track)
            })
            .collect())
    }

    /// Adds songs to the end of a playlist, at most 100 per request.
    // https://developer.spotify.com/documentation/web-api/reference/add-items-to-playlist
    pub fn add_to_playlist(&self, playlist_id: &str, uris: &[String]) -> Result<(), Error> {
        for chunk in uris.chunks(100) {
            let request = &RequestBuilder::new(
                format!("v1/playlists/{playlist_id}/items"),
                Method::Post,
                Some(json!({ "uris": chunk })),
            );
            self.send_empty_json(request)?;
        }
        Ok(())
    }

    /// Removes every copy of these songs from a playlist.
    // https://developer.spotify.com/documentation/web-api/reference/remove-playlist-items
    pub fn remove_from_playlist(&self, playlist_id: &str, uris: &[String]) -> Result<(), Error> {
        for chunk in uris.chunks(100) {
            let items: Vec<_> = chunk.iter().map(|uri| json!({ "uri": uri })).collect();
            let request = &RequestBuilder::new(
                format!("v1/playlists/{playlist_id}/items"),
                Method::Delete,
                Some(json!({ "items": items })),
            );
            self.send_empty_json(request)?;
        }
        Ok(())
    }
}

/// The most results of each kind a search may ask for. Spotify cut it from 50 to 10 for
/// developer apps in March 2026, and refuses a search that asks for more.
pub const SEARCH_LIMIT: usize = 10;

/// Search endpoints.
impl WebApi {
    // https://developer.spotify.com/documentation/web-api/reference/search/
    pub fn search(
        &self,
        query: &str,
        topics: &[SearchTopic],
        limit: usize,
    ) -> Result<SearchResults, Error> {
        // Spotify answers a query over 144 characters with a 404.
        let query: String = query.trim().chars().take(140).collect();
        let limit = limit.clamp(1, SEARCH_LIMIT);
        match self.search_once(&query, topics, limit, 0, true) {
            // Spotify has tightened what developer apps may ask before: ask again, plainly.
            Err(Error::WebApiStatus(400 | 500 | 502 | 503)) => {
                log::warn!("search refused, asking again with fewer results");
                self.search_once(&query, topics, 5, 0, false)
            }
            result => result,
        }
    }

    /// The songs for a search from `offset` on, a page at a time.
    pub fn search_more_tracks(
        &self,
        query: &str,
        offset: usize,
    ) -> Result<Vector<Arc<Track>>, Error> {
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            return Ok(crate::demo::more_tracks(offset));
        }
        let query: String = query.trim().chars().take(140).collect();
        let topics = [SearchTopic::Track];
        let found = match self.search_once(&query, &topics, SEARCH_LIMIT, offset, true) {
            Err(Error::WebApiStatus(400 | 500 | 502 | 503)) => {
                self.search_once(&query, &topics, 5, offset, false)?
            }
            result => result?,
        };
        Ok(found.tracks)
    }

    fn search_once(
        &self,
        query: &str,
        topics: &[SearchTopic],
        limit: usize,
        offset: usize,
        market: bool,
    ) -> Result<SearchResults, Error> {
        #[derive(Deserialize)]
        struct ApiSearchResults {
            artists: Option<Page<Artist>>,
            albums: Option<Page<Arc<Album>>>,
            tracks: Option<Page<Arc<Track>>>,
            playlists: Option<Page<Playlist>>,
        }

        let encoded_query = urlencoding::encode(query);
        let type_query_param = topics.iter().map(SearchTopic::as_str).join(",");
        let mut request = RequestBuilder::new("v1/search", Method::Get, None)
            .query("q", encoded_query)
            .query("type", &type_query_param)
            .query("limit", limit.to_string());
        if offset > 0 {
            request = request.query("offset", offset.to_string());
        }
        if market {
            request = request.query("market", "from_token");
        }

        let result: ApiSearchResults = self.load(&request)?;

        let artists = result.artists.map_or_else(Vector::new, |page| page.items);
        let albums = result.albums.map_or_else(Vector::new, |page| page.items);
        let tracks = result.tracks.map_or_else(Vector::new, |page| page.items);
        let playlists = result.playlists.map_or_else(Vector::new, |page| page.items);

        Ok(SearchResults {
            query: query.into(),
            artists,
            albums,
            tracks,
            playlists,
        })
    }

    /// The page a pasted Spotify link points at.
    pub fn resolve_link(&self, link: &SpotifyUrl) -> Result<Route, Error> {
        Ok(match link {
            SpotifyUrl::Playlist(id) => Route::Playlist(self.get_playlist(id)?.link()),
            SpotifyUrl::Artist(id) => Route::Artist(self.get_artist(id)?.link()),
            SpotifyUrl::Album(id) => Route::Album(self.get_album(id)?.data.link()),
            SpotifyUrl::Track(id) => Route::Album(
                self.get_track(id)?
                    .album
                    .clone()
                    .ok_or_else(|| Error::WebApiError("That song has no album".to_string()))?,
            ),
        })
    }
}

/// Song Radio.
impl WebApi {
    /// Build a "Song Radio" station from a single seed track.
    ///
    /// Spotify's web player powers "Go to song radio" with the internal
    /// `inspiredby-mix` service on `spclient`, which turns a seed URI into a
    /// generated playlist.
    pub fn song_radio(&self, seed: TrackId) -> Result<Vector<Arc<Track>>, Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct SeedToPlaylist {
            #[serde(default)]
            media_items: Vec<MediaItem>,
        }

        #[derive(Deserialize)]
        struct MediaItem {
            uri: String,
        }

        let seed_id = seed.0.to_base62();
        let request = RequestBuilder::new(
            format!("inspiredby-mix/v2/seed_to_playlist/spotify:track:{seed_id}"),
            Method::Get,
            None,
        )
        .set_base_uri("spclient.wg.spotify.com")
        .query("response-format", "json")
        .header("app-platform", "WebPlayer")
        // `inspiredby-mix` rejects the Web API OAuth token (403); it needs the
        // first-party Login5 bearer + client-token, same as api-partner.
        .partner_auth();

        let response: SeedToPlaylist = self.load(&request)?;

        let playlist_id = response
            .media_items
            .iter()
            .find_map(|item| item.uri.strip_prefix("spotify:playlist:"))
            .ok_or_else(|| {
                Error::WebApiError("song_radio: no playlist URI in response".to_string())
            })?;

        self.get_playlist_tracks(playlist_id)
    }
}

/// Image endpoints.
impl WebApi {
    /// The image file itself (JPEG, PNG or WebP), from the disk cache or the network.
    pub fn get_image_bytes(&self, uri: Arc<str>) -> Result<Vec<u8>, Error> {
        #[cfg(feature = "demo")]
        if crate::demo::active() {
            return crate::demo::image_bytes(&uri)
                .ok_or_else(|| Error::WebApiError("No demo image".into()));
        }
        match self.cache.get_image_bytes_from_disk(&uri) {
            Some(bytes) => Ok(bytes),
            None => self.download_image(&uri),
        }
    }

    /// Downloads an image file and keeps it in the disk cache.
    fn download_image(&self, uri: &Arc<str>) -> Result<Vec<u8>, Error> {
        // Split the URI into its components
        let parsed = url::Url::parse(uri).map_err(|err| Error::WebApiError(err.to_string()))?;

        let protocol = parsed.scheme();
        let base_uri = parsed
            .host_str()
            .ok_or_else(|| Error::WebApiError(format!("Not an image address: {uri}")))?;
        let path = parsed.path().trim_start_matches('/');

        let mut queries = std::collections::HashMap::new();
        for (k, v) in parsed.query_pairs() {
            queries.insert(k.to_string(), v.to_string());
        }

        let request = RequestBuilder::new(path, Method::Get, None)
            .set_protocol(protocol)
            .set_base_uri(base_uri);

        let response = self.with_retry(&request)?;
        let mut body = Vec::new();
        response.into_body().into_reader().read_to_end(&mut body)?;

        // Save raw image data to disk cache
        self.cache.save_image_to_disk(uri, &body);
        Ok(body)
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Error::WebApiError(err.to_string())
    }
}

impl From<ureq::Error> for Error {
    fn from(err: ureq::Error) -> Self {
        Error::WebApiError(err.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Error::WebApiError(err.to_string())
    }
}

impl From<image::ImageError> for Error {
    fn from(err: image::ImageError) -> Self {
        Error::WebApiError(err.to_string())
    }
}

#[derive(Debug, Clone)]
enum Method {
    Post,
    Delete,
    Get,
}

/// Spotify's reason in an error body (`{"error": {"message", "reason"}}`), in plain words. Some
/// answers are only a sentence, which says it as it is.
fn refusal(body: &str) -> Option<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        let said = body.trim().trim_end_matches('.');
        let sentence = !said.is_empty() && said.len() < 200 && !said.contains(['<', '\n']);
        return sentence.then(|| said.to_string());
    };
    let error = &value["error"];
    let message = error["message"].as_str().unwrap_or_default().trim();
    let said = match error["reason"].as_str().unwrap_or_default() {
        "PREMIUM_REQUIRED" => "this Spotify account needs Premium".to_string(),
        "NO_ACTIVE_DEVICE" => "Spotify has no active device to play on".to_string(),
        _ if !message.is_empty() => message.to_string(),
        _ => return None,
    };
    Some(said)
}

/// What to say while Spotify has asked the app to wait.
fn slow_down(wait: Duration) -> String {
    let minutes = wait.as_secs().div_ceil(60);
    let when = if minutes <= 1 {
        "a minute".to_string()
    } else {
        format!("{minutes} minutes")
    };
    format!(
        "Spotify asked Psst to slow down. Try again in {when}; the limit belongs to your \
         developer app and clears on its own."
    )
}

// Creating a new URI builder so aid in the creation of uris with extendable queries.
#[derive(Debug, Clone)]
struct RequestBuilder {
    protocol: String,
    base_uri: String,
    path: String,
    queries: HashMap<String, String>,
    headers: HashMap<String, String>,
    method: Method,
    body: Option<serde_json::Value>,
    // When set, authenticate with the first-party Login5 bearer + client-token
    // (for `api-partner.spotify.com`) instead of the Web API OAuth token.
    partner_auth: bool,
}

impl RequestBuilder {
    // By default, we use https and the api.spotify.com
    fn new(path: impl Display, method: Method, body: Option<serde_json::Value>) -> Self {
        Self {
            protocol: "https".to_string(),
            base_uri: "api.spotify.com".to_string(),
            path: path.to_string(),
            queries: HashMap::new(),
            headers: HashMap::new(),
            method,
            body,
            partner_auth: false,
        }
    }

    /// Authenticate this request with the first-party Login5 bearer +
    /// client-token, as required by `api-partner.spotify.com`.
    fn partner_auth(mut self) -> Self {
        self.partner_auth = true;
        self
    }

    fn query(mut self, key: impl Display, value: impl Display) -> Self {
        self.queries.insert(key.to_string(), value.to_string());
        self
    }

    fn header(mut self, key: impl Display, value: impl Display) -> Self {
        self.headers.insert(key.to_string(), value.to_string());
        self
    }

    fn set_protocol(mut self, protocol: impl Display) -> Self {
        self.protocol = protocol.to_string();
        self
    }
    fn get_headers(&self) -> &HashMap<String, String> {
        &self.headers
    }
    fn get_body(&self) -> Option<&serde_json::Value> {
        self.body.as_ref()
    }
    fn get_method(&self) -> &Method {
        &self.method
    }
    fn set_base_uri(mut self, url: impl Display) -> Self {
        self.base_uri = url.to_string();
        self
    }
    fn build(&self) -> String {
        let mut url = format!("{}://{}/{}", self.protocol, self.base_uri, self.path);
        if !self.queries.is_empty() {
            url.push('?');
            url.push_str(
                &self
                    .queries
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("&"),
            );
        }
        url
    }
}

#[cfg(test)]
mod tests {
    use super::refusal;

    #[test]
    fn spotify_refusals_read_as_reasons() {
        let premium = r#"{"error":{"status":403,"message":"Player command failed: Premium required","reason":"PREMIUM_REQUIRED"}}"#;
        assert_eq!(
            refusal(premium).as_deref(),
            Some("this Spotify account needs Premium")
        );
        let other = r#"{"error":{"status":403,"message":"Player command failed: Restriction violated","reason":"UNKNOWN"}}"#;
        assert_eq!(
            refusal(other).as_deref(),
            Some("Player command failed: Restriction violated")
        );
        assert_eq!(
            refusal("Too many devices for this account.").as_deref(),
            Some("Too many devices for this account")
        );
        assert_eq!(refusal("<html><title>403 Forbidden</title></html>"), None);
        assert_eq!(refusal(""), None);
        assert_eq!(refusal(r#"{"error":{"status":403}}"#), None);
    }
}
