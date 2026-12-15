//! `vitae site serve`: a preview of the site while you edit. It builds the
//! site into `out/site-preview` (never the folder you publish), serves it on
//! 127.0.0.1 only, and builds again whenever a file of the data folder
//! changes. Each page it serves carries a small script that asks
//! [`BUILD_PATH`] for the build's number and reloads when it changes, or
//! shows the error when a build fails (the last good build stays served).
//!
//! The parts that decide what a request gets ([`reply`], [`resolve`],
//! [`decode`], [`allowed_host`]) and whether the data changed
//! ([`snapshot`]) are plain functions, tested without a socket. The CLI
//! prints what each build came to.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use tiny_http::{Header, Method, Request, Response, Server};

use super::pages::{INDEX_FILE, file_for};
use super::theme::NOT_FOUND;
use super::write::{allowed_hidden, is_plain_part};
use super::{Built, Options};
use crate::error::{Error, Result};
use crate::fsutil::{file_name, is_hidden, read_dir_optional, stays_inside, walk};
use crate::render::OUT_DIR;
use crate::store::Store;

/// Where a preview is built, inside the data folder.
pub const PREVIEW: &str = "out/site-preview";

/// The port a preview serves on unless told otherwise.
pub const PORT: u16 = 8080;

/// [`BUILD_PATH`] as a literal, so [`RELOAD`] can hold it too.
macro_rules! build_path {
    () => {
        "/__vitae/build"
    };
}

/// The address a preview's pages ask for the build's number and error.
pub const BUILD_PATH: &str = build_path!();

/// How often a preview looks for a request, and for a changed file.
const POLL: Duration = Duration::from_millis(500);

/// The names a preview answers to, with its port. It listens on 127.0.0.1
/// only, so these are the names a browser on this machine uses for it.
const HOSTS: [&str; 2] = [HOST, "localhost"];

/// The address a preview listens on: this machine only.
pub const HOST: &str = "127.0.0.1";

/// The script each served page gets, after its opening tag (which carries
/// the number of the build the page came from): it polls [`BUILD_PATH`]
/// every second, reloads the page when the number changes, and shows a
/// failed build's error in a banner (as text, never as HTML).
const RELOAD: &str = concat!(
    r#"
(() => {
  const first = Number(document.currentScript.dataset.build);
  const check = async () => {
    try {
      const state = await (await fetch(""#,
    build_path!(),
    r#"", { cache: "no-store" })).json();
      if (state.build !== first) return location.reload();
      let banner = document.getElementById("__vitae-preview-error");
      if (state.error && !banner) {
        banner = document.createElement("pre");
        banner.id = "__vitae-preview-error";
        banner.style.cssText = "position:fixed;left:0;right:0;bottom:0;margin:0;padding:1rem;max-height:40vh;overflow:auto;white-space:pre-wrap;background:#7a1f2b;color:#fff;z-index:9999";
        document.body.append(banner);
      }
      if (state.error) banner.textContent = "vitae could not build the site:\n" + state.error;
      else if (banner) banner.remove();
    } catch (err) {}
    setTimeout(check, 1000);
  };
  check();
})();
</script>"#
);

/// The page for an address with nothing there, when the site has no
/// `404.html` (or nothing is built yet): a page, so it gets the reload
/// script and shows why a first build failed.
const NOTHING_HERE: &str = "<!doctype html>\n<meta charset=\"utf-8\">\n<title>Not found</title>\n\
     <body>\n<p>Nothing here (yet).</p>\n</body>\n";

/// Content types by file extension; anything else is
/// `application/octet-stream`.
const TYPES: [(&str, &str); 26] = [
    ("html", "text/html; charset=utf-8"),
    ("htm", "text/html; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("mjs", "text/javascript; charset=utf-8"),
    ("json", "application/json"),
    ("webmanifest", "application/manifest+json"),
    ("xml", "application/xml"),
    ("txt", "text/plain; charset=utf-8"),
    ("bib", "text/plain; charset=utf-8"),
    ("csv", "text/csv; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("ico", "image/x-icon"),
    ("pdf", "application/pdf"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("woff2", "font/woff2"),
    ("woff", "font/woff"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
];

/// What a preview has built: the number of its last good build, and the
/// error of the last one when it failed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The number of the last good build that changed something (0 before
    /// the first).
    pub build: u64,
    /// Why the last build failed, if it did.
    pub error: Option<String>,
}

/// A response: its status, content type, body, and where it redirects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// The HTTP status.
    pub status: u16,
    /// The content type.
    pub content_type: &'static str,
    /// The body.
    pub body: Vec<u8>,
    /// The address a redirect points to.
    pub location: Option<String>,
}

/// What one build of a preview came to: the site, or why it failed (the
/// last good build is still served). A failed build does not stop the
/// preview.
pub type Outcome = Result<Built>;

/// The data folder's files, each with the time it last changed.
pub type Snapshot = BTreeMap<String, SystemTime>;

/// A running preview.
pub struct Preview {
    /// The data folder.
    store: Store,
    /// How each build is made.
    options: Options,
    /// The server, on 127.0.0.1.
    server: Server,
    /// The address it serves on.
    address: SocketAddr,
    /// Where the preview is built.
    root: PathBuf,
    /// What has been built.
    state: State,
    /// The data folder's files when the last build began (`None` when it
    /// could not be read).
    seen: Option<Snapshot>,
}

impl Preview {
    /// Starts serving [`PREVIEW`] of `store` on 127.0.0.1 at `port` (any
    /// free port for 0). Nothing is built until [`Preview::rebuild`] or a
    /// [`Preview::step`].
    ///
    /// # Errors
    ///
    /// When the port cannot be had.
    pub fn start(store: &Store, options: Options, port: u16) -> Result<Self> {
        let refused = |why: String| Error::Usage(format!("cannot serve on {HOST}:{port}: {why}"));
        let server = Server::http((HOST, port)).map_err(|err| refused(err.to_string()))?;
        let address = server
            .server_addr()
            .to_ip()
            .ok_or_else(|| refused("no IP address".into()))?;
        Ok(Self {
            store: store.clone(),
            options,
            server,
            address,
            root: store.path(PREVIEW),
            state: State::default(),
            seen: None,
        })
    }

    /// The address it serves on.
    #[must_use]
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// What has been built.
    #[must_use]
    pub fn state(&self) -> &State {
        &self.state
    }

    /// Answers the next request, if one comes within a moment; then, if a
    /// file of the data folder changed, builds again and says what that came
    /// to.
    ///
    /// # Errors
    ///
    /// When the server fails.
    pub fn step(&mut self) -> Result<Option<Outcome>> {
        let request = self
            .server
            .recv_timeout(POLL)
            .map_err(|err| Error::io(Path::new("the preview server"), err))?;
        if let Some(request) = request {
            answer(request, &self.root, &self.state, self.address.port());
        }
        let changed = snapshot(&self.store).ok() != self.seen;
        Ok(changed.then(|| self.rebuild()))
    }

    /// Builds the site into the preview folder. A failure keeps the last
    /// good build served and is kept in [`Preview::state`]; a build that
    /// changed nothing keeps its number, so open pages do not reload.
    ///
    /// # Errors
    ///
    /// When the data folder cannot be read or the site cannot be built:
    /// what the CLI shows, not a reason to stop serving.
    pub fn rebuild(&mut self) -> Outcome {
        let seen = snapshot(&self.store);
        self.seen = seen.as_ref().ok().cloned();
        let built = seen
            .and_then(|_| self.store.load())
            .and_then(|loaded| super::build(&self.store, &loaded, &self.options, &self.root));
        match &built {
            Ok(built) => {
                if built.written.any() || self.state.build == 0 {
                    self.state.build += 1;
                }
                self.state.error = None;
            }
            Err(err) => self.state.error = Some(err.to_string()),
        }
        built
    }
}

/// Answers `request`: only from this machine's names for the preview
/// ([`allowed_host`]), only GET and HEAD, as [`reply`] decides. A client
/// that went away is no error.
fn answer(request: Request, root: &Path, state: &State, port: u16) {
    let host = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Host"))
        .map(|header| header.value.as_str());
    let reply = if !allowed_host(host, port) {
        text(403, "This preview answers only to 127.0.0.1 and localhost")
    } else if matches!(request.method(), Method::Get | Method::Head) {
        reply(root, request.url(), state)
    } else {
        text(405, "Only GET and HEAD are served")
    };
    let _ = request.respond(response(reply));
}

/// `reply` as an HTTP response: never cached, never sniffed for another
/// type.
fn response(reply: Reply) -> Response<std::io::Cursor<Vec<u8>>> {
    let header = |name: &str, value: &str| Header::from_bytes(name, value).ok();
    let allow = (reply.status == 405).then_some("GET, HEAD");
    let headers = [
        header("Content-Type", reply.content_type),
        header("Cache-Control", "no-store"),
        header("X-Content-Type-Options", "nosniff"),
        reply
            .location
            .as_deref()
            .and_then(|to| header("Location", to)),
        allow.and_then(|methods| header("Allow", methods)),
    ];
    let mut response = Response::from_data(reply.body).with_status_code(reply.status);
    for header in headers.into_iter().flatten() {
        response.add_header(header);
    }
    response
}

/// Whether `host`, a request's `Host` header, names this preview:
/// 127.0.0.1 or localhost with `port`. A page that pointed a name of its
/// own at 127.0.0.1 (DNS rebinding) sends that name, and gets nothing.
#[must_use]
pub fn allowed_host(host: Option<&str>, port: u16) -> bool {
    host.is_some_and(|host| {
        HOSTS.iter().any(|name| {
            host.eq_ignore_ascii_case(&format!("{name}:{port}"))
                || (port == 80 && host.eq_ignore_ascii_case(name))
        })
    })
}

/// What the preview in `root` answers for the address `url`: the build's
/// state at [`BUILD_PATH`]; a file of the site, its pages with the reload
/// script; a folder named without its `/`, a redirect to it; else the
/// site's not-found page with status 404.
#[must_use]
pub fn reply(root: &Path, url: &str, state: &State) -> Reply {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    if path == BUILD_PATH {
        let json = serde_json::json!({ "build": state.build, "error": state.error });
        return plain(200, "application/json", json.to_string().into_bytes());
    }
    let Some((decoded, file)) = decode(path).and_then(|decoded| {
        let file = resolve(root, &decoded)?;
        Some((decoded, file))
    }) else {
        return not_found(root, state);
    };
    let folder = file.ends_with(INDEX_FILE) && !decoded.ends_with(INDEX_FILE);
    if folder && !decoded.ends_with('/') {
        let mut moved = text(301, "Moved");
        moved.location = Some(format!("/{}/", path.trim_start_matches('/')));
        return moved;
    }
    match std::fs::read(&file) {
        Ok(bytes) => served(200, &file, bytes, state.build),
        Err(_) => not_found(root, state),
    }
}

/// The site's not-found page with status 404, or [`NOTHING_HERE`] when
/// it has none.
fn not_found(root: &Path, state: &State) -> Reply {
    let page =
        resolve(root, NOT_FOUND.url).and_then(|file| Some((std::fs::read(&file).ok()?, file)));
    match page {
        Some((bytes, file)) => served(404, &file, bytes, state.build),
        None => served(
            404,
            Path::new(&file_for(NOT_FOUND.url)),
            NOTHING_HERE.into(),
            state.build,
        ),
    }
}

/// `bytes` of `file` as a reply with `status`, a page with the reload
/// script (for build number `build`) added before `</body>`.
fn served(status: u16, file: &Path, bytes: Vec<u8>, build: u64) -> Reply {
    let content_type = content_type(file);
    if !content_type.starts_with("text/html") {
        return plain(status, content_type, bytes);
    }
    let page = String::from_utf8_lossy(&bytes);
    let script = format!(r#"<script data-build="{build}">{RELOAD}"#);
    let parts = page
        .rfind("</body>")
        .and_then(|at| Some((page.get(..at)?, page.get(at..)?)));
    let body = match parts {
        Some((head, tail)) => format!("{head}{script}\n{tail}"),
        None => format!("{page}{script}"),
    };
    plain(status, content_type, body.into_bytes())
}

/// A reply that redirects nowhere.
fn plain(status: u16, content_type: &'static str, body: Vec<u8>) -> Reply {
    Reply {
        status,
        content_type,
        body,
        location: None,
    }
}

/// A plain-text reply.
fn text(status: u16, message: &str) -> Reply {
    plain(status, "text/plain; charset=utf-8", message.into())
}

/// The address path `path` with its `%XX` escapes decoded, or `None` when
/// one is malformed, or it decodes to something that is not UTF-8 or holds a
/// NUL.
#[must_use]
pub fn decode(path: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let hex = [rest.next()?, rest.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0'))
}

/// The file in `root` that serves the (decoded) address path `path`: the
/// file itself, or a folder's `index.html`. `None` for anything that would
/// leave `root` or reach what a site does not publish: a part that is not
/// plain (`..`, a backslash, a hidden name but `.well-known`), or a
/// symbolic link out of it.
#[must_use]
pub fn resolve(root: &Path, path: &str) -> Option<PathBuf> {
    let mut file = root.to_path_buf();
    for part in path.split('/').filter(|part| !part.is_empty()) {
        if !is_plain_part(part) {
            return None;
        }
        file.push(part);
    }
    if file.is_dir() {
        file.push(INDEX_FILE);
    }
    (file.is_file() && stays_inside(root, &file)).then_some(file)
}

/// The content type of `path`, from its extension.
#[must_use]
pub fn content_type(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map_or("application/octet-stream", |(_, kind)| kind)
}

/// Every file of `store`'s data folder that a build may read, with the time
/// it last changed: everything but `out/` (where sites and renders go) and
/// hidden files (`.git`, the lock, `.schema/`; a site's `.well-known/` and
/// `.nojekyll` count). Files at the top may be symbolic links (a
/// `publications.bib` kept elsewhere), and are followed.
///
/// # Errors
///
/// When a folder cannot be read.
pub fn snapshot(store: &Store) -> Result<Snapshot> {
    let mut times = Snapshot::new();
    let mut note = |rel: String, path: &Path| {
        if let Ok(time) = std::fs::metadata(path).and_then(|meta| meta.modified()) {
            times.insert(rel, time);
        }
    };
    for path in read_dir_optional(store.dir())? {
        let name = file_name(&path);
        if is_hidden(&name) || name == OUT_DIR {
            continue;
        }
        if path.is_dir() {
            for (file, rel) in walk(&path, allowed_hidden)? {
                note(format!("{name}/{rel}"), &file);
            }
        } else {
            note(name, &path);
        }
    }
    Ok(times)
}

#[cfg(test)]
mod tests;
