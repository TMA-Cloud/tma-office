//! The few file calls an office page needs. Paths and fields are TMA Cloud's public API.

use serde::Deserialize;

use crate::http::{Body, Error, bytes, json, send};

/// The file a page was opened for, and what this person may do with it.
#[derive(Debug, Clone)]
pub struct Access {
    /// Who has it open here, as TMA Cloud's id for them.
    pub user: String,
    pub id: String,
    pub name: String,
    /// The folder it is in; `None` is the top one.
    pub folder: Option<String>,
    /// The content version read; a save names it, so it never lands on someone else's newer one.
    pub version: i64,
    pub may_edit: bool,
    pub may_create: bool,
    pub may_download: bool,
    /// Signs comments and tracked changes.
    pub author: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    name: String,
    parent_id: Option<String>,
    content_version: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    name: String,
    content_version: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: String,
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
        user: profile.id.clone(),
        id: id.to_owned(),
        folder: info.parent_id,
        version: info.content_version,
        name: info.name,
        may_edit: profile.may("files.edit"),
        may_create: profile.may("files.upload"),
        may_download: profile.may("files.download"),
        author: profile.name.filter(|n| !n.trim().is_empty()).unwrap_or(profile.email),
    })
}

/// The stored file's version now.
pub async fn version(id: &str) -> Result<i64, Error> {
    let info: Info = json(send("GET", &format!("/api/files/{}/info", encoded(id)), Body::None).await?).await?;
    Ok(info.content_version)
}

/// A file this site serves beside the pages, such as a font.
pub async fn fetch_file(path: &str) -> Result<Vec<u8>, Error> {
    bytes(send("GET", path, Body::None).await?).await
}

pub async fn download(id: &str) -> Result<Vec<u8>, Error> {
    bytes(send("GET", &format!("/api/files/{}/download?inline=1", encoded(id)), Body::None).await?).await
}

/// Takes or renews the edit lock. `Some` is who holds it instead, as the start of a sentence:
/// "You are" when it is the same person in another window.
pub async fn lock(id: &str, user: &str) -> Result<Option<String>, Error> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Holder {
        user_id: String,
        name: String,
    }
    #[derive(Deserialize)]
    struct Answer {
        acquired: bool,
        lock: Holder,
    }
    let answer: Answer = json(send("POST", &format!("/api/files/{}/lock", encoded(id)), Body::None).await?).await?;
    let holder = answer.lock;
    let who = if holder.user_id == user { "You are".into() } else { format!("{} is", holder.name) };
    Ok((!answer.acquired).then_some(who))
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
    // The server reads the fields as they come, so the version goes before the file.
    let form = form(&[("baseVersion", &version.to_string())], name, data)?;
    let path = format!("/api/files/{}/replace", encoded(id));
    let item: Item = json(send("POST", &path, Body::Form(&form)).await?).await?;
    Ok(item.content_version)
}

/// Stores a new file beside `like` and answers it, with the name TMA Cloud gave it.
pub async fn create(like: &Access, name: &str, data: &[u8]) -> Result<Access, Error> {
    let folder = like.folder.as_deref().map(|folder| ("parentId", folder));
    let form = form(folder.as_slice(), name, data)?;
    let item: Item = json(send("POST", "/api/files/upload", Body::Form(&form)).await?).await?;
    Ok(Access { id: item.id, name: item.name, version: item.content_version, ..like.clone() })
}

fn form(fields: &[(&str, &str)], name: &str, data: &[u8]) -> Result<web_sys::FormData, Error> {
    let fill = || {
        let form = web_sys::FormData::new()?;
        for (field, value) in fields {
            form.append_with_str(field, value)?;
        }
        form.append_with_blob_and_filename("file", &crate::page::blob(data)?, name)?;
        Ok(form)
    };
    fill().map_err(|_: wasm_bindgen::JsValue| Error::local("The file couldn't be sent."))
}

/// Renames the stored file; answers the name TMA Cloud gave it.
pub async fn rename(id: &str, name: &str) -> Result<String, Error> {
    let change = serde_json::json!({ "id": id, "name": name }).to_string();
    let item: Item = json(send("POST", "/api/files/rename", Body::Json(&change)).await?).await?;
    Ok(item.name)
}
