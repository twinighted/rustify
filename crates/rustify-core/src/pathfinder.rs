use crate::catalog::ArtistShelf;
use crate::client::ApiClient;
use crate::error::SpotifyError;
use serde_json::{json, Value};
use rustify_proto::endpoints::*;
use rustify_proto::graphql;

/// Only these read operations may enter the on-disk catalog cache. Mutations and account actions
/// always go to Spotify.
fn cacheable(operation: &str) -> bool {
    matches!(
        operation,
        "browseAll"
            | "browsePage"
            | "browseSection"
            | "canvas"
            | "fetchLibraryTracks"
            | "fetchPlaylist"
            | "getAlbum"
            | "getAlbumPage"
            | "getAudiobooksMetadata"
            | "getEpisodeOrChapter"
            | "getTrack"
            | "home"
            | "homeSection"
            | "libraryV3"
            | "queryArtistDiscographyAll"
            | "queryArtistOverview"
            | "queryPodcastEpisodes"
            | "queryShowMetadataV2"
            | "queryWhatsNewFeed"
            | "recentSearches"
            | "recents"
            | "searchDesktop"
            | "searchGroup"
            | "searchSuggestions"
            | "userTopContent"
            | "watchFeedEntity"
            | "watchFeedView"
    )
}

#[derive(Clone)]
pub struct Pathfinder {
    api: ApiClient,
}

impl Pathfinder {
    pub fn new(api: ApiClient) -> Self {
        Self { api }
    }

    /// POST /pathfinder/v2/query with a persisted query definition.
    pub async fn query(
        &self,
        operation_name: &str,
        sha256_hash: &str,
        variables: Value,
    ) -> Result<Value, SpotifyError> {
        self.query_with_cache(operation_name, sha256_hash, variables, true).await
    }

    async fn query_with_cache(
        &self,
        operation_name: &str,
        sha256_hash: &str,
        variables: Value,
        cache: bool,
    ) -> Result<Value, SpotifyError> {
        let url = format!("{API_PARTNER_BASE}{PATH_PATHFINDER_V2_QUERY}");
        let body = json!({
            "variables": variables,
            "operationName": operation_name,
            "extensions": {
                "persistedQuery": { "version": 1, "sha256Hash": sha256_hash }
            }
        });
        // Catalog reads are cached on disk so pages reopen without a network round trip, and an
        // older copy is used when offline. Only allowlisted read operations and the signed-in
        // listener's own namespace are cached; disk work stays off the async workers.
        let scope = self.api.cache_scope();
        let cache = cache && cacheable(operation_name) && scope.is_some();
        let key = format!(
            "{}:{operation_name}:{sha256_hash}:{variables}",
            scope.as_deref().unwrap_or_default()
        );
        let max_age = if matches!(
            operation_name,
            "home" | "homeSection" | "queryWhatsNewFeed" | "searchDesktop" | "searchSuggestions"
                | "searchGroup" | "recentSearches" | "libraryV3"
        ) {
            std::time::Duration::from_secs(5 * 60)
        } else {
            std::time::Duration::from_secs(30 * 60)
        };
        if cache {
            let load_key = key.clone();
            let cached = tokio::task::spawn_blocking(move || crate::catalog_cache::load(&load_key, max_age))
                .await
                .ok()
                .flatten();
            if let Some(cached) = cached {
                return Ok(cached);
            }
        }
        match self.api.post_json(&url, &body).await {
            Ok(value) => {
                let failed = value
                    .get("errors")
                    .and_then(Value::as_array)
                    .is_some_and(|e| !e.is_empty());
                if cache && !failed {
                    let store_key = key.clone();
                    let store_value = value.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        crate::catalog_cache::store(&store_key, &store_value)
                    })
                    .await;
                }
                Ok(value)
            }
            Err(error) if cache => {
                let stale_key = key.clone();
                let stale = tokio::task::spawn_blocking(move || {
                    crate::catalog_cache::load_stale(&stale_key)
                })
                .await
                .ok()
                .flatten();
                stale.ok_or(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Runs a persisted operation from the extracted web-player definitions.
    /// Returns an error if the response contains a GraphQL `errors` array.
    pub async fn web(&self, name: &str, variables: Value) -> Result<Value, SpotifyError> {
        let def = rustify_proto::web_graphql::find(name).ok_or_else(|| SpotifyError::Status {
            status: 0,
            body: format!("unknown web GraphQL operation: {name}"),
        })?;
        let v = self.query(def.name, def.hash, variables).await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    /// Runs a GraphQL account operation (mutation or read) without reading or filling the catalog
    /// cache. Account changes must always reach Spotify.
    pub async fn web_uncached(&self, name: &str, variables: Value) -> Result<Value, SpotifyError> {
        let def = rustify_proto::web_graphql::find(name).ok_or_else(|| SpotifyError::Status {
            status: 0,
            body: format!("unknown web GraphQL operation: {name}"),
        })?;
        let v = self.query_with_cache(def.name, def.hash, variables, false).await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    pub(crate) async fn persisted(&self, name: &str, variables: Value) -> Result<Value, SpotifyError> {
        let def = graphql::find(name).ok_or_else(|| SpotifyError::Status {
            status: 0,
            body: format!("unknown GraphQL query: {name}"),
        })?;
        self.query(def.name, def.hash, variables).await
    }

    /// `[verified]` getTrack query: variables `{ "uri": "spotify:track:<id>" }`.
    pub async fn get_track(&self, uri: &str) -> Result<Value, SpotifyError> {
        self.persisted("getTrack", json!({ "uri": uri })).await
    }

    /// `[verified]` home query with desktop variables.
    pub async fn home(&self, facet: &str, time_zone: &str) -> Result<Value, SpotifyError> {
        let mut variables = json!({
            "includeHomeChapterVideoCards": false,
            "homeEndUserIntegration": "INTEGRATION_DESKTOP",
            "timeZone": time_zone,
            "sp_t": "",
            "facet": facet,
            "sectionItemsLimit": 10,
            "includeEpisodeContentRatingsV2": false
        });
        if let Some(code) = crate::client::language_code() {
            variables["locale"] = json!(code);
        }
        self.persisted("home", variables).await
    }

    /// New releases of the artists the account follows, the last one first.
    pub async fn whats_new(&self) -> Result<Value, SpotifyError> {
        let vars = json!({ "offset": 0, "limit": 50, "onlyUnPlayedItems": false, "includedContentTypes": ["ALBUM"], "includeEpisodeContentRatingsV2": false });
        self.persisted("queryWhatsNewFeed", vars).await
    }

    /// Everything Spotify calls new, as it answers, to compare with what the page New shows.
    #[cfg(feature = "lab")]
    pub async fn report_new(&self) -> Value {
        let zone = crate::time_zone::local().unwrap_or_else(|| "UTC".into());
        let said = |r: Result<Value, SpotifyError>| r.unwrap_or_else(|e| json!({ "failed": e.to_string() }));
        let home = said(self.home("", &zone).await);
        let mut sections = Vec::new();
        let mut albums = serde_json::Map::new();
        for s in home.pointer("/data/home/sectionContainer/sections/items").and_then(Value::as_array).into_iter().flatten() {
            let uri = s.get("uri").and_then(Value::as_str).unwrap_or("").to_owned();
            let title = s.pointer("/data/title/transformedLabel").or_else(|| s.pointer("/data/title/translatedBaseText")).cloned();
            let new = title.as_ref().and_then(Value::as_str).is_some_and(|t| t.to_lowercase().contains("new"));
            let more = if new {
                let vars = json!({ "uri": uri, "timeZone": zone, "sp_t": "", "sectionItemsOffset": 0, "sectionItemsLimit": 50, "homeEndUserIntegration": "INTEGRATION_DESKTOP", "includeEpisodeContentRatingsV2": false });
                said(self.persisted("homeSection", vars).await)
            } else {
                Value::Null
            };
            for i in s.pointer("/sectionItems/items").and_then(Value::as_array).into_iter().flatten().filter(|_| new) {
                let uri = i.get("uri").and_then(Value::as_str).unwrap_or("");
                if uri.starts_with("spotify:album:") {
                    let a = said(self.get_album_page(uri, 0).await);
                    albums.insert(uri.into(), json!({ "name": a.pointer("/data/albumUnion/name"), "date": a.pointer("/data/albumUnion/date"), "type": a.pointer("/data/albumUnion/type") }));
                }
            }
            sections.push(json!({ "uri": uri, "title": title, "total": s.pointer("/sectionItems/totalCount"), "count": s.pointer("/sectionItems/items").and_then(Value::as_array).map(Vec::len), "more": more }));
        }
        json!({ "sections": sections, "albums": albums, "feed": said(self.whats_new().await), "chips": home.pointer("/data/home/homeChips") })
    }

    /// `[verified]` browseAll query for browse category tiles.
    pub async fn browse_all(&self) -> Result<Value, SpotifyError> {
        self.persisted(
            "browseAll",
            json!({
                "pagePagination": { "offset": 0, "limit": 10 },
                "sectionPagination": { "offset": 0, "limit": 99 },
                "browseEndUserIntegration": "INTEGRATION_DESKTOP"
            }),
        )
        .await
    }

    /// The page of a genre, from the section at `offset` on. The variables are those of the desktop client.
    pub async fn browse_page(&self, uri: &str, offset: u64) -> Result<Value, SpotifyError> {
        let v = self
            .persisted(
                "browsePage",
                json!({
                    "pagePagination": { "offset": offset, "limit": 10 },
                    "sectionPagination": { "offset": 0, "limit": 10 },
                    "uri": uri,
                    "browseEndUserIntegration": "INTEGRATION_DESKTOP",
                    "includeEpisodeContentRatingsV2": false
                }),
            )
            .await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    /// What is in one section of such a page, from `offset` on.
    pub async fn browse_section(&self, uri: &str, offset: u64) -> Result<Value, SpotifyError> {
        let v = self
            .persisted(
                "browseSection",
                json!({
                    "pagination": { "offset": offset, "limit": SECTION_PAGE },
                    "uri": uri,
                    "browseEndUserIntegration": "INTEGRATION_DESKTOP",
                    "includeEpisodeContentRatingsV2": false
                }),
            )
            .await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    /// What is in one shelf of Home, from `offset` on.
    pub async fn home_section(&self, uri: &str, time_zone: &str, offset: u64) -> Result<Value, SpotifyError> {
        let mut variables = json!({
            "includeHomeChapterVideoCards": false,
            "uri": uri,
            "homeEndUserIntegration": "INTEGRATION_DESKTOP",
            "timeZone": time_zone,
            "sp_t": "",
            "sectionItemsOffset": offset,
            "sectionItemsLimit": SECTION_PAGE,
            "includeEpisodeContentRatingsV2": false
        });
        if let Some(code) = crate::client::language_code() {
            variables["locale"] = json!(code);
        }
        let v = self.persisted("homeSection", variables).await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    /// Name, author and cover of audiobooks.
    pub async fn audiobooks(&self, uris: &[String]) -> Result<Value, SpotifyError> {
        self.persisted("getAudiobooksMetadata", json!({ "uris": uris })).await
    }

    /// The page behind one shelf of an artist.
    pub async fn artist_shelf(&self, uri: &str, shelf: ArtistShelf) -> Result<Value, SpotifyError> {
        let name = match shelf {
            ArtistShelf::AppearsOn => "queryArtistAppearsOn",
            ArtistShelf::Related => "queryArtistRelated",
            ArtistShelf::Featuring => "queryArtistFeaturing",
        };
        let v = self.persisted(name, json!({ "uri": uri })).await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    /// `[verified]` searchDesktop query.
    pub async fn search_desktop(&self, search_term: &str) -> Result<Value, SpotifyError> {
        self.persisted(
            "searchDesktop",
            json!({
                "searchTerm": search_term,
                "offset": 0,
                "limit": 30,
                "numberOfTopResults": 5,
                "includeAudiobooks": true,
                "includeArtistHasConcertsField": false,
                "includePreReleases": true,
                "includeAlbumPreReleases": false,
                "includeAuthors": true,
                "includeEpisodeContentRatingsV2": false,
                "isPrefix": null,
                "sectionFilters": ["GENERIC"],
                "clientFeatures": []
            }),
        )
        .await
    }

    /// `[verified]` one page of a single result group, e.g. `searchPlaylists`.
    /// The server rejects `offset + limit` above 1000.
    pub async fn search_group(
        &self,
        operation: &str,
        search_term: &str,
        offset: u64,
        limit: u64,
    ) -> Result<Value, SpotifyError> {
        let v = self
            .persisted(
                operation,
                json!({
                    "searchTerm": search_term,
                    "offset": offset,
                    "limit": limit,
                    "numberOfTopResults": 5,
                    "includeAudiobooks": true,
                    "includeArtistHasConcertsField": false,
                    "includePreReleases": true,
                    "includeAlbumPreReleases": false,
                    "includeAuthors": true,
                    "includeEpisodeContentRatingsV2": false
                }),
            )
            .await?;
        ensure_no_errors(&v)?;
        Ok(v)
    }

    /// `[verified]` getAlbum query.
    pub async fn get_album(&self, uri: &str) -> Result<Value, SpotifyError> {
        self.get_album_page(uri, 0).await
    }

    /// Tracks of an album from `offset` on, at most [`ALBUM_PAGE`] of them.
    pub async fn get_album_page(&self, uri: &str, offset: usize) -> Result<Value, SpotifyError> {
        self.persisted(
            "getAlbum",
            json!({ "uri": uri, "locale": "", "offset": offset, "limit": ALBUM_PAGE }),
        )
        .await
    }

    /// `[verified]` queryArtistDiscographyAll (used to find the earliest release).
    pub async fn artist_discography_all(
        &self,
        uri: &str,
        offset: u64,
        limit: u64,
    ) -> Result<Value, SpotifyError> {
        self.persisted(
            "queryArtistDiscographyAll",
            json!({ "uri": uri, "offset": offset, "limit": limit }),
        )
        .await
    }

    /// `[verified]` queryArtistOverview query.
    pub async fn artist_overview(&self, uri: &str) -> Result<Value, SpotifyError> {
        self.persisted(
            "queryArtistOverview",
            json!({
                "uri": uri,
                "locale": "",
                "preReleaseV2": false,
                "includeMusicVideoPreviews": false
            }),
        )
        .await
    }
}

/// How much of a section is asked for at once.
pub(crate) const SECTION_PAGE: u64 = 50;

/// Most tracks the server returns for one album request.
pub const ALBUM_PAGE: usize = 50;

/// Converts a GraphQL response with non-empty `errors` into a `SpotifyError`.
pub fn ensure_no_errors(v: &Value) -> Result<(), SpotifyError> {
    let Some(errors) = v.get("errors").and_then(|e| e.as_array()) else {
        return Ok(());
    };
    if errors.is_empty() {
        return Ok(());
    }
    let message = errors
        .iter()
        .filter_map(|e| e.get("message").and_then(|m| m.as_str()))
        .collect::<Vec<_>>()
        .join("; ");
    Err(SpotifyError::Status {
        status: 200,
        body: if message.is_empty() {
            format!("GraphQL errors: {errors:?}")
        } else {
            format!("GraphQL errors: {message}")
        },
    })
}
