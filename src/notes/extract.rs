//! Turns a captured note into text, by kind.

use std::io::Read;

use laravel::storage;
use serde::Deserialize;

use super::link;
use crate::llm::{self, Purpose};
use crate::models::Note;

/// What reading a note produced. `title` fills the note's title when it has none of its own.
#[derive(Debug, Default)]
pub struct Extracted {
    pub text: String,
    pub title: Option<String>,
}

const VISION_PROMPT: &str = "You read one image for a personal knowledge base.
Reply with a JSON object with two keys:
- \"ocr_text\": every piece of text visible in the image, in reading order, or an empty string.
- \"description\": 2 to 3 sentences describing what the image shows.";

const DOCUMENT_PROMPT: &str = "You read one document for a personal knowledge base.
Reply with a JSON object with two keys:
- \"full_text\": the document's whole text, with its headings as markdown headings.
- \"page_count\": the number of pages.";

#[derive(Deserialize, Default)]
#[serde(default)]
struct Vision {
    ocr_text: String,
    description: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Document {
    full_text: String,
}

async fn bytes(note: &Note) -> Result<Vec<u8>, String> {
    let path = note.storage_path.as_deref().ok_or("The note has no file.")?;
    storage::get_with_limit(path, super::MAX_FILE_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| "The note's file is missing.".to_owned())
}

/// The text of a .docx: the paragraphs of `word/document.xml`, tags removed.
pub fn docx_text(bytes: &[u8]) -> Result<String, String> {
    let unreadable = || "The Word file couldn't be opened.".to_owned();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| unreadable())?;
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .map_err(|_| unreadable())?
        .take(50 * 1024 * 1024)
        .read_to_string(&mut xml)
        .map_err(|_| unreadable())?;
    let mut out = String::new();
    let mut rest = xml.as_str();
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else { break };
        let tag = &rest[start + 1..start + end];
        if tag.starts_with("/w:p") || tag.starts_with("w:br") {
            out.push('\n');
        } else if tag.starts_with("w:tab") {
            out.push('\t');
        }
        rest = &rest[start + end + 1..];
    }
    let text = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");
    Ok(text
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned())
}

pub async fn extract(note: &Note) -> Result<Extracted, String> {
    match note.kind.as_str() {
        "text" => {
            if let Some(text) = note.raw_text.as_deref().filter(|text| !text.trim().is_empty()) {
                return Ok(Extracted {
                    text: text.to_owned(),
                    title: None,
                });
            }
            let bytes = bytes(note).await?;
            Ok(Extracted {
                text: String::from_utf8_lossy(&bytes).into_owned(),
                title: None,
            })
        }
        "link" => {
            let url = note.source_url.as_deref().ok_or("The note has no link.")?;
            let page = link::fetch(url).await?;
            if !page.readable() {
                return Err(
                    "The page had nothing to read. It may need JavaScript or a sign-in, which Anaya can't do.".into(),
                );
            }
            Ok(Extracted {
                text: page.markdown(url),
                title: page.title.clone(),
            })
        }
        "image" => {
            let bytes = bytes(note).await?;
            let mime = note.mime.as_deref().unwrap_or("image/jpeg");
            let answer = llm::ask(Purpose::NoteVision)
                .system(VISION_PROMPT)
                .user("Read this image.")
                .image(bytes, mime)
                .json()
                .send()
                .await
                .map_err(|error| error.0)?;
            let vision: Vision = answer.json().map_err(|error| error.0)?;
            let text = [vision.ocr_text.trim(), vision.description.trim()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            Ok(Extracted { text, title: None })
        }
        "video" => Ok(Extracted {
            text: format!(
                "Video attachment: {}",
                note.original_filename.as_deref().unwrap_or("video")
            ),
            title: None,
        }),
        _ => {
            let bytes = bytes(note).await?;
            let name = note
                .original_filename
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let mime = note.mime.as_deref().unwrap_or_default();
            if mime == "application/pdf" {
                let answer = llm::ask(Purpose::NoteDocument)
                    .system(DOCUMENT_PROMPT)
                    .user("Read this document.")
                    .document(bytes)
                    .json()
                    .send()
                    .await
                    .map_err(|error| error.0)?;
                let document: Document = answer.json().map_err(|error| error.0)?;
                return Ok(Extracted {
                    text: document.full_text,
                    title: None,
                });
            }
            if name.ends_with(".docx") || mime.contains("officedocument.wordprocessingml") {
                return Ok(Extracted {
                    text: docx_text(&bytes)?,
                    title: None,
                });
            }
            if let Ok(text) = std::str::from_utf8(&bytes)
                && !text.contains('\0')
            {
                return Ok(Extracted {
                    text: text.to_owned(),
                    title: None,
                });
            }
            Err(
                "Anaya can't read this kind of file yet. It is kept, and you can add your own notes to find it by."
                    .into(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::docx_text;

    #[test]
    fn a_docx_reads_as_paragraphs() {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            zip.start_file::<_, ()>("word/document.xml", zip::write::FileOptions::default())
                .unwrap();
            zip.write_all(
                br#"<w:document><w:body><w:p><w:r><w:t>Tea &amp; biscuits</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r></w:p></w:body></w:document>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(docx_text(buffer.get_ref()).unwrap(), "Tea & biscuits\nSecond");
    }
}
