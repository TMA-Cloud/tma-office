//! The few file calls an office page needs. Paths and fields are TMA Cloud's public API.

use serde::Deserialize;

use crate::http::{Body, Error, bytes, json, send};

/// The file a page was opened for, and what this person may do with it.
#[derive(Debug, Clone)]
pub struct Access {
    pub id: String,
    pub name: String,
    /// The content version read; a save names it, so it never lands on someone else's newer one.
    pub version: i64,
    pub may_edit: bool,
    pub may_download: bool,
    /// Signs comments and tracked changes.
    pub author: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    name: String,
    parent_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    #[serde(default)]
    content_version: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    email: String,
    name: Option<String>,
    #[serde(default)]
    is_sub_user: bool,
    #[serde(default)]
    permissions: Vec<String>,
}

impl Profile {
    fn may(&self, permission: &str) -> bool {
        !self.is_sub_user || self.permissions.iter().any(|p| p == permission)
    }
}

fn encoded(part: &str) -> String {
    js_sys::encode_uri_component(part).into()
}

/// The file `?file=` names.
pub async fn open(id: &str) -> Result<Access, Error> {
    let info: Info = json(send("GET", &format!("/api/files/{}/info", encoded(id)), Body::None).await?).await?;
    let profile: Profile = json(send("GET", "/api/profile", Body::None).await?).await?;
    Ok(Access {
        id: id.to_owned(),
        version: version(id, info.parent_id.as_deref()).await?,
        name: info.name,
        may_edit: profile.may("files.edit"),
        may_download: profile.may("files.download"),
        author: profile.name.filter(|n| !n.trim().is_empty()).unwrap_or(profile.email),
    })
}

/// `/info` doesn't report the content version yet, so it is looked up in the file's folder.
async fn version(id: &str, parent: Option<&str>) -> Result<i64, Error> {
    let mut cursor: Option<String> = None;
    loop {
        let mut path = "/api/files?background=true".to_owned();
        if let Some(parent) = parent {
            path += &format!("&parentId={}", encoded(parent));
        }
        if let Some(cursor) = &cursor {
            path += &format!("&cursor={}", encoded(cursor));
        }
        let response = send("GET", &path, Body::None).await?;
        cursor = response.headers().get("x-next-cursor").ok().flatten();
        let items: Vec<Item> = json(response).await?;
        if let Some(item) = items.iter().find(|i| i.id == id) {
            return Ok(item.content_version);
        }
        if cursor.is_none() {
            return Err(Error::local("The file is no longer in its folder."));
        }
    }
}

/// A file this site serves beside the pages, such as a font.
pub async fn fetch_file(path: &str) -> Result<Vec<u8>, Error> {
    bytes(send("GET", path, Body::None).await?).await
}

pub async fn download(id: &str) -> Result<Vec<u8>, Error> {
    bytes(send("GET", &format!("/api/files/{}/download?inline=1", encoded(id)), Body::None).await?).await
}

/// Takes or renews the edit lock. `Some(name)` is who holds it instead.
pub async fn lock(id: &str) -> Result<Option<String>, Error> {
    #[derive(Deserialize)]
    struct Holder {
        name: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        acquired: bool,
        lock: Holder,
    }
    let answer: Answer = json(send("POST", &format!("/api/files/{}/lock", encoded(id)), Body::None).await?).await?;
    Ok((!answer.acquired).then_some(answer.lock.name))
}

/// Gives the lock up, also while the page is closing.
pub fn unlock_on_leave(id: &str) {
    let path = format!("/api/files/{}/lock", encoded(id));
    wasm_bindgen_futures::spawn_local(async move {
        let _ = send("DELETE", &path, Body::LastWords).await;
    });
}

/// Replaces the stored file if it is still at `version`; answers its new version.
pub async fn replace(id: &str, name: &str, version: i64, data: &[u8]) -> Result<i64, Error> {
    let failed = |_| Error::local("The file couldn't be sent.");
    let form = web_sys::FormData::new().map_err(failed)?;
    // The server reads the fields as they come, so the version goes before the file.
    form.append_with_str("baseVersion", &version.to_string()).map_err(failed)?;
    form.append_with_blob_and_filename("file", &crate::page::blob(data).map_err(failed)?, name).map_err(failed)?;
    let item: Item =
        json(send("POST", &format!("/api/files/{}/replace", encoded(id)), Body::Form(&form)).await?).await?;
    Ok(item.content_version)
}
