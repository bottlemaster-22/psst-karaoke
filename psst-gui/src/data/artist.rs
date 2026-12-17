use std::sync::Arc;

use im::Vector;
use serde::{Deserialize, Serialize};

use crate::data::{Album, Image};

#[derive(Clone, Deserialize)]
pub struct Artist {
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub images: Vector<Image>,
}

impl Artist {
    pub fn image(&self, width: f64, height: f64) -> Option<&Image> {
        Image::at_least_of_size(&self.images, width, height)
    }

    pub fn link(&self) -> ArtistLink {
        ArtistLink {
            id: self.id.clone(),
            name: self.name.clone(),
        }
    }
}

#[derive(Clone)]
pub struct ArtistAlbums {
    pub albums: Vector<Arc<Album>>,
    pub singles: Vector<Arc<Album>>,
    pub compilations: Vector<Arc<Album>>,
    pub appears_on: Vector<Arc<Album>>,
}

/// Everything the artist page reads out of a single `queryArtistOverview`
/// response: the info panel and the related artists shown below the albums.
#[derive(Clone)]
pub struct ArtistOverview {
    pub top_tracks: Vector<Arc<crate::data::Track>>,
    pub info: ArtistInfo,
    pub related: Vector<Artist>,
}

#[derive(Clone)]
pub struct ArtistInfo {
    pub main_image: Arc<str>,
    pub stats: ArtistStats,
    pub bio: String,
}

#[derive(Clone)]
pub struct ArtistStats {
    pub followers: i64,
    pub monthly_listeners: i64,
    pub world_rank: i64,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct ArtistLink {
    pub id: Arc<str>,
    pub name: Arc<str>,
}

impl ArtistLink {
    pub fn url(&self) -> String {
        format!("https://open.spotify.com/artist/{id}", id = self.id)
    }
}
