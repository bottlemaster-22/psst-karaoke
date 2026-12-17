use std::sync::Arc;

use im::Vector;
use serde::{Deserialize, Serialize};
use time::{formatting::Formattable, macros::format_description, Date};

use crate::data::{ArtistLink, Image, Track};

#[derive(Clone, Deserialize)]
pub struct Album {
    pub id: Arc<str>,
    pub name: Arc<str>,
    pub album_type: AlbumType,
    #[serde(default)]
    pub images: Vector<Image>,
    #[serde(default)]
    pub artists: Vector<ArtistLink>,
    #[serde(default)]
    pub copyrights: Vector<Copyright>,
    #[serde(default)]
    #[serde(deserialize_with = "super::utils::deserialize_first_page")]
    pub tracks: Vector<Arc<Track>>,
    #[serde(deserialize_with = "super::utils::deserialize_date_option")]
    pub release_date: Option<Date>,
    pub release_date_precision: Option<DatePrecision>,
}

impl Album {
    pub fn release(&self) -> String {
        self.release_with_format(match self.release_date_precision {
            Some(DatePrecision::Year) | None => format_description!("[year]"),
            Some(DatePrecision::Month) => format_description!("[month repr:long] [year]"),
            Some(DatePrecision::Day) => format_description!("[month repr:long] [day], [year]"),
        })
    }

    pub fn release_year(&self) -> String {
        self.release_with_format(format_description!("[year]"))
    }

    fn release_with_format(&self, format: &(impl Formattable + ?Sized)) -> String {
        self.release_date
            .as_ref()
            .map(|date| date.format(format).expect("invalid format"))
            .unwrap_or_default()
    }

    pub fn image(&self, width: f64, height: f64) -> Option<&Image> {
        Image::at_least_of_size(&self.images, width, height)
    }

    pub fn link(&self) -> AlbumLink {
        AlbumLink {
            id: self.id.clone(),
            name: self.name.clone(),
            images: self.images.clone(),
        }
    }

    pub fn into_tracks_with_context(self: Arc<Self>) -> Vector<Arc<Track>> {
        let album_link = self.link();
        self.tracks
            .iter()
            .map(|track| {
                let mut track = track.as_ref().clone();
                track.album = Some(album_link.clone());
                Arc::new(track)
            })
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize)]
pub struct AlbumLink {
    pub id: Arc<str>,
    pub name: Arc<str>,
    #[serde(default)]
    pub images: Vector<Image>,
}

impl AlbumLink {
    pub fn image(&self, width: f64, height: f64) -> Option<&Image> {
        Image::at_least_of_size(&self.images, width, height)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AlbumType {
    #[default]
    Album,
    Single,
    Compilation,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatePrecision {
    Year,
    Month,
    Day,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Copyright {
    pub text: Arc<str>,
}
