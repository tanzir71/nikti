//! The webview cannot launch URLs. Hand off an exact destination to the
//! default application only after a separate, native, single-use decision.
use super::{GATE, Url, err, log, policy};
use tauri::WebviewWindow;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_opener::OpenerExt;

const WEB: &str = "Open in browser";
const MAIL: &str = "Open email draft";

fn target(address: &str) -> Result<(Url, Url, &'static str), String> {
    let invalid = "Choose a public web address or a single email recipient.";
    if address.len() > 2048 || address.chars().any(char::is_control) {
        return Err(invalid.into());
    }
    let link = Url::parse(address).map_err(|_| invalid)?;
    let (audit, action) = match link.scheme() {
        "http" | "https" => (link.clone(), WEB),
        "mailto"
            if link.query().is_none() && link.fragment().is_none() && link.host().is_none() =>
        {
            let (name, domain) = link.path().split_once('@').ok_or(invalid)?;
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
                || !domain
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            {
                return Err(invalid.into());
            }
            // Use only the domain in the policy check and log. No DNS lookup.
            (
                Url::parse(&format!("https://{domain}/")).map_err(|_| invalid)?,
                MAIL,
            )
        }
        _ => return Err(invalid.into()),
    };
    let domain = audit.domain().ok_or(invalid)?;
    if !crate::coverage::government::public_host(domain)
        || domain.ends_with('.')
        || domain.ends_with(".localhost")
        || audit.password().is_some()
        || !audit.username().is_empty()
    {
        return Err(invalid.into());
    }
    Ok((link, audit, action))
}

#[tauri::command]
pub async fn open_external_link(window: WebviewWindow, address: String) -> Result<(), String> {
    if window.label() != "main" || !window.is_focused().map_err(err)? {
        return Err("Return to the main window to open this link.".into());
    }
    let (link, audit, action) = target(&address)?;
    let check = || {
        policy(&audit, "external", action).inspect_err(|reason| {
            let _ = log(&audit, "external", action, 0, Some(reason));
        })
    };
    check()?;
    let destination = link.to_string();
    let parent = window.clone();
    let approved = tauri::async_runtime::spawn_blocking(move || {
        let notice = if action == MAIL {
            "Your mail application will open a new draft. Nothing will be sent."
        } else {
            "Your browser will receive this address and use its own cookies and network settings."
        };
        parent
            .dialog()
            .message(format!("{destination}\n\n{notice}"))
            .parent(&parent)
            .title(action)
            .buttons(MessageDialogButtons::OkCancelCustom(
                action.into(),
                "Cancel".into(),
            ))
            .blocking_show()
    })
    .await
    .map_err(err)?;
    if !approved {
        log(&audit, "external", action, 0, Some("Cancelled"))?;
        return Ok(());
    }
    check()?;
    let id = log(&audit, "external", action, 0, None)?;
    if window
        .opener()
        .open_url(link.to_string(), None::<String>)
        .is_err()
    {
        let gate = GATE.get().ok_or("Network settings unavailable.")?;
        gate.db
            .with_connection(|db| {
                db.execute(
                    "UPDATE network_log SET blocked_reason='Application unavailable' WHERE id=?1",
                    [id],
                )
            })
            .map_err(err)?;
        return Err("The default application could not open the link.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_web_and_plain_recipient_links_are_eligible() {
        for address in [
            "file:///test.pdf",
            "javascript:void(0)",
            "tel:123",
            "mailto:a@example.org?body=test",
            "https://name@example.org/report",
            "https://127.0.0.1",
            "https://portal.internal",
        ] {
            assert!(target(address).is_err());
        }
        let (_, domain, action) = target("mailto:contact@example.org").unwrap();
        assert_eq!(domain.as_str(), "https://example.org/");
        assert_eq!(action, MAIL);
        assert_eq!(target("https://example.org/report").unwrap().2, WEB);
    }
}
