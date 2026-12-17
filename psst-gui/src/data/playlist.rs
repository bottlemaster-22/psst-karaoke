use std::sync::Arc;

use im::Vector;
use serde::{Deserialize, Deserializer, Serialize};

use crate::data::utils::sanitize_html_string;
use crate::data::{user::PublicUser, Image};

#[derive(Clone, Debug, Deserialize)]
pub struct Playlist {
    pub id: Arc<str>,
    pub name: Arc<str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vector<Image>>,
    #[serde(deserialize_with = "deserialize_description")]
    pub description: Arc<str>,
    // `tracks` is deprecated in favour of `items`; both can be present, so
    // only one of them can be read.
    #[serde(rename = "items")]
    #[serde(deserialize_with = "deserialize_track_count")]
    #[serde(default)]
    pub track_count: Option<usize>,
    pub owner: PublicUser,
    #[serde(default)]
    pub collaborative: bool,
}

impl Playlist {
    pub fn link(&self) -> PlaylistLink {
        PlaylistLink {
            id: self.id.clone(),
            name: self.name.clone(),
        }
    }

    pub fn image(&self, width: f64, height: f64) -> Option<&Image> {
        self.images
            .as_ref()
            .and_then(|images| Image::at_least_of_size(images, width, height))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct PlaylistLink {
    pub id: Arc<str>,
    pub name: Arc<str>,
}

fn deserialize_track_count<'de, D>(deserializer: D) -> Result<Option<usize>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    struct PlaylistTracksRef {
        total: Option<usize>,
    }

    Ok(Option::<PlaylistTracksRef>::deserialize(deserializer)?.and_then(|tracks| tracks.total))
}

fn deserialize_description<'de, D>(deserializer: D) -> Result<Arc<str>, D::Error>
where
    D: Deserializer<'de>,
{
    let description: String = String::deserialize(deserializer)?;
    Ok(sanitize_html_string(&description))
}
