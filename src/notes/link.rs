//! Reads a web page for a link note. Every hop goes through the private-network guard, redirects
//! are followed by hand, and only the page's metadata and visible text are kept.

use laravel::http::client::{self, reqwest};
use laravel::time::ToSpan;
use scraper::{Html, Selector};
use url::Url;

use crate::deadlines::guard;

const MAX_HOPS: usize = 5;
const MAX_TEXT: usize = 120_000;
const AGENT: &str = "Mozilla/5.0 (compatible; Anaya-Notes/1.0)";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Page {
    pub title: Option<String>,
    pub description: Option<String>,
    pub site: Option<String>,
    pub author: Option<String>,
    pub canonical: Option<String>,
    pub text: String,
}

impl Page {
    /// The note's text: a short metadata block, then the page's own words.
    pub fn markdown(&self, url: &str) -> String {
        let mut out = String::new();
        if let Some(title) = &self.title {
            out.push_str(&format!("# {title}\n\n"));
        }
        if let Some(description) = &self.description {
            out.push_str(&format!("{description}\n\n"));
        }
        out.push_str(&format!("- Link: {}\n", self.canonical.as_deref().unwrap_or(url)));
        if let Some(site) = &self.site {
            out.push_str(&format!("- Site: {site}\n"));
        }
        if let Some(author) = &self.author {
            out.push_str(&format!("- Author: {author}\n"));
        }
        if !self.text.is_empty() {
            out.push('\n');
            out.push_str(&self.text);
        }
        out.trim().to_owned()
    }

    /// Whether there is anything to catalog.
    pub fn readable(&self) -> bool {
        self.text.chars().count() >= 200
            || (self.title.is_some()
                && self
                    .description
                    .as_deref()
                    .is_some_and(|text| text.chars().count() >= 30))
    }
}

fn clean(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// Pulls the metadata and visible text out of a page.
pub fn parse(html: &str) -> Page {
    let document = Html::parse_document(html);
    let meta = |names: &[&str]| -> Option<String> {
        for name in names {
            let selector = Selector::parse(&format!("meta[property=\"{name}\"], meta[name=\"{name}\"]")).ok()?;
            if let Some(content) = document
                .select(&selector)
                .filter_map(|element| element.value().attr("content"))
                .find_map(clean)
            {
                return Some(content);
            }
        }
        None
    };
    let title = meta(&["og:title", "twitter:title"]).or_else(|| {
        let selector = Selector::parse("title").ok()?;
        document
            .select(&selector)
            .next()
            .and_then(|element| clean(&element.text().collect::<String>()))
    });
    let canonical = Selector::parse("link[rel=\"canonical\"]").ok().and_then(|selector| {
        document
            .select(&selector)
            .find_map(|element| element.value().attr("href").map(str::to_owned))
    });

    let mut text = String::new();
    if let Ok(body) = Selector::parse("body") {
        let skip = [
            "script", "style", "noscript", "svg", "template", "nav", "footer", "iframe",
        ];
        for root in document.select(&body) {
            for node in root.descendants() {
                let Some(piece) = node.value().as_text() else { continue };
                let hidden = node.ancestors().any(|ancestor| {
                    ancestor
                        .value()
                        .as_element()
                        .is_some_and(|element| skip.contains(&element.name()))
                });
                if hidden {
                    continue;
                }
                if let Some(piece) = clean(piece) {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(&piece);
                }
                if text.len() > MAX_TEXT {
                    break;
                }
            }
        }
    }
    let text: String = text.chars().take(MAX_TEXT).collect();

    Page {
        title,
        description: meta(&["og:description", "twitter:description", "description"]),
        site: meta(&["og:site_name"]),
        author: meta(&["author", "article:author"]),
        canonical,
        text,
    }
}

/// Fetches a public page. Errors are plain and never echo the address.
pub async fn fetch(address: &str) -> Result<Page, String> {
    let mut url = Url::parse(address).map_err(|_| "That link isn't a web address Anaya can read.".to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only http and https links can be read.".to_owned());
    }
    for _ in 0..=MAX_HOPS {
        guard::check(&url).await.map_err(str::to_owned)?;
        let response = client::get(url.as_str())
            .header("user-agent", AGENT)
            .accept("text/html, application/xhtml+xml;q=0.9, */*;q=0.5")
            .timeout(20.seconds())
            .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    "The site took too long to answer.".to_owned()
                } else {
                    "Couldn't reach the site.".to_owned()
                }
            })?;
        if response.redirect() {
            let location = response
                .header("location")
                .ok_or_else(|| "The site sent a redirect with no address.".to_owned())?;
            url = url
                .join(location)
                .map_err(|_| "The site redirected to an address Anaya can't read.".to_owned())?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err("The site redirected to an address Anaya can't read.".to_owned());
            }
            continue;
        }
        if !response.successful() {
            return Err(format!("The site answered HTTP {}.", response.status().as_u16()));
        }
        return Ok(parse(&response.text()));
    }
    Err("The site redirected too many times.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_and_visible_text_come_out() {
        let page = parse(
            r#"<html><head><title>Fallback</title>
            <meta property="og:title" content="Brewing green tea">
            <meta name="description" content="Water at 80 degrees, two minutes, no longer.">
            <link rel="canonical" href="https://example.com/tea"></head>
            <body><nav>Menu</nav><h1>Brewing</h1><p>Use   soft water.</p><script>var x = 1;</script></body></html>"#,
        );
        assert_eq!(page.title.as_deref(), Some("Brewing green tea"));
        assert_eq!(
            page.description.as_deref(),
            Some("Water at 80 degrees, two minutes, no longer.")
        );
        assert_eq!(page.canonical.as_deref(), Some("https://example.com/tea"));
        assert_eq!(page.text, "Brewing Use soft water.");
        assert!(page.readable());
        assert!(
            page.markdown("https://example.com/tea?x=1")
                .starts_with("# Brewing green tea")
        );
    }

    #[test]
    fn an_empty_shell_is_not_readable() {
        let page = parse("<html><head><title>App</title></head><body><div id=root></div></body></html>");
        assert!(!page.readable());
    }
}
