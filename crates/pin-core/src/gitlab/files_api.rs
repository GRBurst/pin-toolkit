//! The Files API read of one followed file (V1e-1a §F.4; VD54, VD76, D452):
//! `GET {base}/projects/{path}/repository/files/{file}/raw?ref={ref}`.
//! Crate-private: reached only through `Ctx::gitlab_file` with an
//! [`Admitted`](crate::follow::Admitted) (D443, D507).

use super::{GitLabClient, url_encode};
use crate::policy::ProjectPath;

/// The largest followed file read, in bytes (VD54).
const MAX_FILE: usize = 1 << 20;

/// The outcome of one Files API read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRead {
    Text(String),
    /// A 3xx answer; never followed (VD76).
    Moved,
    /// A non-2xx answer.
    Status(u16),
    /// The body exceeds [`MAX_FILE`].
    TooLarge,
    NotUtf8,
    /// A transport error (escaped): its text, and its class, the text
    /// without the request URL (D578, VD74).
    Failed {
        text: String,
        class: String,
    },
}

impl GitLabClient {
    /// One GET of `file` of `p` at `git_ref` (`None`: `HEAD`) with this
    /// client's token.
    pub(crate) async fn file_raw(
        &self,
        p: &ProjectPath,
        file: &str,
        git_ref: Option<&str>,
    ) -> FileRead {
        let failed = |e: reqwest::Error| {
            let esc = |t: String| crate::term::escape(&t).into_owned();
            let text = esc(crate::net::http::transport_error(&e));
            let class = esc(crate::net::http::transport_error(&e.without_url()));
            FileRead::Failed { text, class }
        };
        let url = format!(
            "{}/projects/{}/repository/files/{}/raw?ref={}",
            self.base(),
            p.encoded(),
            url_encode(file),
            git_ref.map_or_else(|| "HEAD".into(), url_encode)
        );
        let mut resp = match self.net.send(self.with_token(self.http.get(url))).await {
            Ok(r) => r,
            Err(e) => return failed(e),
        };
        let status = resp.status();
        if status.is_redirection() {
            return FileRead::Moved;
        }
        if !status.is_success() {
            return FileRead::Status(status.as_u16());
        }
        let mut body = Vec::new();
        loop {
            match resp.chunk().await {
                Ok(Some(c)) if body.len() + c.len() > MAX_FILE => return FileRead::TooLarge,
                Ok(Some(c)) => body.extend_from_slice(&c),
                Ok(None) => break,
                Err(e) => return failed(e),
            }
        }
        String::from_utf8(body).map_or(FileRead::NotUtf8, FileRead::Text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{any, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const TOKEN: &str = "glpat-FILES-API-TOKEN";

    fn acme() -> ProjectPath {
        ProjectPath::parse("Acme/App").expect("valid")
    }

    fn remote(server: &MockServer) -> GitLabClient {
        GitLabClient::try_remote_read(
            format!("{}/api/v4", server.uri()),
            Some(TOKEN.into()),
            false,
        )
        .expect("client")
    }

    /// `file` at `HEAD` of `acme()` answered with `resp`.
    async fn read(resp: ResponseTemplate) -> FileRead {
        let server = MockServer::start().await;
        Mock::given(any()).respond_with(resp).mount(&server).await;
        remote(&server).file_raw(&acme(), "ci.yml", None).await
    }

    #[tokio::test]
    async fn file_raw_path_and_ref_encoded() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(
                "/api/v4/projects/Acme%2FApp/repository/files/templates%2Fa%20b.yml/raw",
            ))
            .and(query_param("ref", "v1/x"))
            .and(header("PRIVATE-TOKEN", TOKEN))
            .respond_with(ResponseTemplate::new(200).set_body_string("a: 1\n"))
            .expect(1)
            .mount(&server)
            .await;
        let got = remote(&server)
            .file_raw(&acme(), "templates/a b.yml", Some("v1/x"))
            .await;
        assert_eq!(got, FileRead::Text("a: 1\n".into()));
        let reqs = server.received_requests().await.expect("recorded");
        assert_eq!(reqs[0].url.query(), Some("ref=v1%2Fx"));
    }

    #[tokio::test]
    async fn file_raw_ref_head_when_none() {
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(200).set_body_string("x"))
            .mount(&server)
            .await;
        let got = remote(&server).file_raw(&acme(), "ci.yml", None).await;
        assert_eq!(got, FileRead::Text("x".into()));
        let reqs = server.received_requests().await.expect("recorded");
        assert_eq!(reqs.len(), 1);
        assert_eq!(
            reqs[0].url.path(),
            "/api/v4/projects/Acme%2FApp/repository/files/ci.yml/raw"
        );
        assert_eq!(reqs[0].url.query(), Some("ref=HEAD"));
        assert_eq!(
            read(ResponseTemplate::new(404)).await,
            FileRead::Status(404)
        );
        assert_eq!(
            read(ResponseTemplate::new(403)).await,
            FileRead::Status(403)
        );
    }

    #[tokio::test]
    async fn file_raw_301_one_request() {
        let server = MockServer::start().await;
        let moved = "/api/v4/projects/123/repository/files/ci.yml/raw?ref=HEAD";
        Mock::given(path("/api/v4/projects/123/repository/files/ci.yml/raw"))
            .respond_with(ResponseTemplate::new(200).set_body_string("moved: 1\n"))
            .mount(&server)
            .await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(301).insert_header("Location", moved))
            .mount(&server)
            .await;
        let got = remote(&server).file_raw(&acme(), "ci.yml", None).await;
        assert_eq!(got, FileRead::Moved);
        let reqs = server.received_requests().await.expect("recorded");
        assert_eq!(reqs.len(), 1, "redirects are never followed (VD76)");
    }

    #[tokio::test]
    async fn file_raw_too_large() {
        let at_cap = "a".repeat(MAX_FILE);
        let over = "a".repeat(MAX_FILE + 1);
        let got = read(ResponseTemplate::new(200).set_body_string(at_cap)).await;
        assert!(
            matches!(&got, FileRead::Text(t) if t.len() == MAX_FILE),
            "1 MiB is read"
        );
        assert_eq!(
            read(ResponseTemplate::new(200).set_body_string(over)).await,
            FileRead::TooLarge
        );
    }

    #[tokio::test]
    async fn file_raw_not_utf8() {
        let body = ResponseTemplate::new(200).set_body_bytes(vec![b'a', 0xff, b'b']);
        assert_eq!(read(body).await, FileRead::NotUtf8);
    }
}
