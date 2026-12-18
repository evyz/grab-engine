use crate::Error;

/// Supported site with the cleaned link where the site has a canonical form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Youtube,
    Instagram(String),
    Tiktok(String),
}
impl Source {
    pub fn parse(link: &str) -> Result<Self, Error> {
        let bad = Error::UnsupportedUrl;
        let u = url::Url::parse(link.trim()).map_err(|_| bad.clone())?;
        if !matches!(u.scheme(), "http" | "https")
            || !u.username().is_empty()
            || u.password().is_some()
            || u.port().is_some()
        {
            return Err(bad);
        }
        let host = u.host_str().ok_or(bad.clone())?;
        if matches!(
            host,
            "youtu.be" | "youtube.com" | "www.youtube-nocookie.com"
        ) || host.ends_with(".youtube.com")
        {
            return Ok(Self::Youtube);
        }
        if host == "tiktok.com" || host.ends_with(".tiktok.com") {
            return Self::tiktok(host, u.path()).ok_or(bad);
        }
        if !matches!(
            host,
            "instagram.com"
                | "www.instagram.com"
                | "m.instagram.com"
                | "instagr.am"
                | "www.instagr.am"
        ) {
            return Err(bad);
        }
        let parts = u.path().trim_matches('/').split('/').collect::<Vec<_>>();
        let (kind, id) = match parts.as_slice() {
            [k, id] | [_, k, id] => (*k, *id),
            _ => return Err(bad),
        };
        let kind = match kind {
            "reels" | "reel" => "reel",
            "p" | "tv" => kind,
            _ => return Err(bad),
        };
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(bad);
        }
        Ok(Self::Instagram(format!(
            "https://www.instagram.com/{kind}/{id}/"
        )))
    }
    // Direct video links and the short links created by the Share button.
    fn tiktok(host: &str, path: &str) -> Option<Self> {
        let word =
            |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
        let parts = path.trim_matches('/').split('/').collect::<Vec<_>>();
        let url = match (host, parts.as_slice()) {
            ("vm.tiktok.com" | "vt.tiktok.com", [code]) if word(code) => {
                format!("https://{host}/{code}/")
            }
            ("tiktok.com" | "www.tiktok.com", ["t", code]) if word(code) => {
                format!("https://www.tiktok.com/t/{code}/")
            }
            ("tiktok.com" | "www.tiktok.com" | "m.tiktok.com", [user, "video", id])
                if user.strip_prefix('@').is_some_and(|u| {
                    u.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
                }) && !id.is_empty()
                    && id.bytes().all(|c| c.is_ascii_digit()) =>
            {
                format!("https://www.tiktok.com/{user}/video/{id}")
            }
            _ => return None,
        };
        Some(Self::Tiktok(url))
    }
    /// The link without tracking parameters. Unknown links are only trimmed.
    pub fn normalized(link: &str) -> String {
        match Self::parse(link) {
            Ok(Self::Instagram(url) | Self::Tiktok(url)) => url,
            _ => link.trim().into(),
        }
    }
}
#[test]
fn source_links() {
    assert_eq!(
        Source::normalized("https://instagram.com/person/reels/AB_-9/?igsh=x"),
        "https://www.instagram.com/reel/AB_-9/"
    );
    for link in [
        "https://www.instagram.com/p/abc/",
        "https://instagram.com/tv/123",
        "https://instagram.com/reel/xyz",
    ] {
        assert!(matches!(Source::parse(link), Ok(Source::Instagram(_))))
    }
    for link in [
        "https://instagram.com/profile/",
        "https://instagram.com.evil.org/p/id",
        "https://instagram.com@evil.org/p/id",
        "file:///p/id",
        "https://instagram.com/reel/",
    ] {
        assert!(Source::parse(link).is_err())
    }
    assert_eq!(Source::parse("https://youtu.be/abc"), Ok(Source::Youtube));
}
#[test]
fn tiktok_links() {
    for (link, url) in [
        (
            "https://www.tiktok.com/@vchen518/video/7718633745951067399?is_from_webapp=1",
            "https://www.tiktok.com/@vchen518/video/7718633745951067399",
        ),
        (
            "https://m.tiktok.com/@a.b-c_d/video/123/",
            "https://www.tiktok.com/@a.b-c_d/video/123",
        ),
        (
            "https://vm.tiktok.com/ZSe4FqkKd",
            "https://vm.tiktok.com/ZSe4FqkKd/",
        ),
        (
            "https://vt.tiktok.com/ZSe4FqkKd/?k=1",
            "https://vt.tiktok.com/ZSe4FqkKd/",
        ),
        (
            "https://tiktok.com/t/ZTRC5xgJp",
            "https://www.tiktok.com/t/ZTRC5xgJp/",
        ),
    ] {
        assert_eq!(Source::parse(link), Ok(Source::Tiktok(url.into())));
        assert_eq!(Source::normalized(link), url);
    }
    for link in [
        "https://www.tiktok.com/@vchen518",
        "https://www.tiktok.com/@vchen518/photo/7718633745951067399",
        "https://www.tiktok.com/@vchen518/video/abc",
        "https://www.tiktok.com/tag/fyp",
        "https://vm.tiktok.com/",
        "https://www.tiktok.com.evil.org/@a/video/1",
        "https://eviltiktok.com/@a/video/1",
    ] {
        assert!(Source::parse(link).is_err(), "{link}");
    }
}
