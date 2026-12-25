//! Lessons: short notes earlier campaigns learned about a repository, fed to the next campaign on
//! it. A lesson that repeats an earlier one counts as a hit instead of a new row. Lessons are
//! untrusted text: never write them into issue comments, pull request bodies or model prompts
//! sent outside the prompt section made for them.

use laravel::db;
use laravel::model::{create, update};

use crate::models::RepoLesson;

/// The most lessons kept per repository. Past it, the least used one goes.
pub const MAX_PER_REPO: usize = 50;
/// How many lessons a campaign prompt gets.
pub const FOR_PROMPT: u64 = 15;
/// The longest lesson kept, in characters.
pub const MAX_LENGTH: usize = 200;
/// The most lessons taken from one agent reply.
pub const PER_REPLY: usize = 2;
/// Lessons shorter than this, once normalized, are ignored.
pub const MIN_KEY: usize = 10;

/// Lowercase words and digits with single spaces, used to match a lesson with an earlier one.
pub fn key(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether two keys say the same thing: one contains the other.
pub fn same(a: &str, b: &str) -> bool {
    a.contains(b) || b.contains(a)
}

fn clip(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    text.chars().take(MAX_LENGTH).collect()
}

/// Records up to two lessons from one reply. Returns how many were new.
pub async fn learn(repository_id: u64, texts: &[String], source: &str) -> laravel::Result<usize> {
    let source: String = source.chars().take(64).collect();
    db::transaction(async |_| {
        db::query!("SELECT id FROM repositories WHERE id = {repository_id} FOR UPDATE")
            .statement()
            .await?;
        let mut known = RepoLesson::query()
            .filter(RepoLesson::repository_id.eq(repository_id))
            .get()
            .await?;
        let mut added = 0;
        for text in texts
            .iter()
            .map(|text| clip(text))
            .filter(|text| key(text).len() >= MIN_KEY)
            .take(PER_REPLY)
        {
            let fresh = key(&text);
            if let Some(found) = known.iter_mut().find(|lesson| same(&key(&lesson.text), &fresh)) {
                update!(found { hits += 1 }).await?;
                continue;
            }
            let lesson = create!(RepoLesson {
                repository_id: repository_id,
                text: text,
                source: source.clone(),
            })
            .await?;
            known.push(lesson);
            added += 1;
        }
        while known.len() > MAX_PER_REPO {
            let Some(weakest) = known
                .iter()
                .enumerate()
                .min_by_key(|(_, lesson)| (lesson.hits, lesson.updated_at, lesson.id))
                .map(|(index, _)| index)
            else {
                break;
            };
            let lesson = known.remove(weakest);
            RepoLesson::query()
                .filter(RepoLesson::id.eq(lesson.id))
                .delete()
                .await?;
        }
        Ok(added)
    })
    .await
}

/// The lessons the next campaign gets: most used first, then most recent.
pub async fn for_prompt(repository_id: u64) -> laravel::Result<Vec<String>> {
    Ok(list(repository_id)
        .await?
        .into_iter()
        .take(FOR_PROMPT as usize)
        .map(|lesson| lesson.text)
        .collect())
}

/// Every lesson on a repository, most used first.
pub async fn list(repository_id: u64) -> laravel::Result<Vec<RepoLesson>> {
    RepoLesson::query()
        .filter(RepoLesson::repository_id.eq(repository_id))
        .order_by(RepoLesson::hits.desc())
        .order_by(RepoLesson::updated_at.desc())
        .order_by(RepoLesson::id.desc())
        .get()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_ignore_case_and_punctuation() {
        assert_eq!(key("Run `npm test`  -- before pushing!"), "run npm test before pushing");
    }

    #[test]
    fn a_lesson_matches_when_one_contains_the_other() {
        assert!(same(&key("run npm test before pushing"), &key("Run npm test")));
        assert!(!same(&key("run npm test"), &key("run cargo test")));
    }

    #[test]
    fn long_lessons_are_clipped() {
        assert_eq!(clip(&"a ".repeat(300)).chars().count(), MAX_LENGTH);
    }
}
