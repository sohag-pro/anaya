use laravel::console::{Console, command};
use laravel::model::{create, update};

use crate::models::User;

/// What a password misses from the operator policy: 12 characters, mixed case, a number and a symbol.
pub fn password_problems(password: &str) -> Vec<&'static str> {
    let mut problems = Vec::new();
    if password.chars().count() < 12 {
        problems.push("at least 12 characters");
    }
    if !(password.chars().any(char::is_lowercase) && password.chars().any(char::is_uppercase)) {
        problems.push("upper and lower case letters");
    }
    if !password.chars().any(|c| c.is_ascii_digit()) {
        problems.push("a number");
    }
    if !password.chars().any(|c| !c.is_alphanumeric()) {
        problems.push("a symbol");
    }
    problems
}

/// Create the operator account, or update its name and password if the email exists.
#[command("user:create")]
pub async fn create_user(
    /// The operator's email address.
    email: String,
    /// The display name.
    #[arg(long, default_value = "Operator")]
    name: String,
    /// The password. Prompted twice when left out.
    #[arg(long)]
    password: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let email = email.trim().to_lowercase();
    if !email.contains('@') || email.len() > 255 {
        console.error("Enter a valid email address.");
        return Ok(1);
    }
    if name.trim().is_empty() || name.chars().count() > 120 {
        console.error("The name must be 1 to 120 characters.");
        return Ok(1);
    }

    let password = match password {
        Some(password) => password,
        None => {
            let first = console.password("Password").required(true).await?;
            let again = console.password("Repeat the password").required(true).await?;
            if first != again {
                console.error("The passwords don't match.");
                return Ok(1);
            }
            first
        }
    };
    let problems = password_problems(&password);
    if !problems.is_empty() {
        console.error(format!("The password needs {}.", problems.join(", ")));
        return Ok(1);
    }

    match User::query().filter(User::email.eq(&email)).first().await? {
        Some(mut user) => {
            update!(user {
                name: name.trim(),
                password: &password
            })
            .await?;
            console.success(format!("Updated {email}."));
        }
        None => {
            create!(User {
                name: name.trim(),
                email: &email,
                password: &password
            })
            .await?;
            console.success(format!("Created {email}."));
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::password_problems;

    #[test]
    fn a_strong_password_has_no_problems() {
        assert!(password_problems("Correct-horse-9").is_empty());
    }

    #[test]
    fn each_missing_requirement_is_named() {
        assert_eq!(
            password_problems("short"),
            vec![
                "at least 12 characters",
                "upper and lower case letters",
                "a number",
                "a symbol"
            ]
        );
    }
}
