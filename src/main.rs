// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]
//! sigmaos-keyring — SigmaOS credential store CLI.
//!
//! Backed by the freedesktop Secret Service (gnome-keyring / KWallet /
//! keepassxc) via oo7. Attributes follow the secret-tool convention:
//! `service` + `account`.

use std::collections::HashMap;
use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use oo7::dbus::{Collection, Service};
use oo7::Secret;

const VERSION: &str = "sigmaos-keyring 0.2.0";

const USAGE: &str = "\
sigmaos-keyring — SigmaOS credential store (freedesktop Secret Service)

USAGE:
    sigmaos-keyring store <service> <account> [secret|-]   Store a secret ('-' = stdin)
    sigmaos-keyring get <service> <account>                Print the stored secret
    sigmaos-keyring list [service]                         List stored items
    sigmaos-keyring delete <service> <account>             Delete a stored secret
    sigmaos-keyring --help | --version

ATTRIBUTES: items are keyed by service= and account= (secret-tool style).
Requires a Secret Service provider (gnome-keyring, KWallet, keepassxc).
";

fn attrs(service: &str, account: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    m.insert("service".to_string(), service.to_string());
    m.insert("account".to_string(), account.to_string());
    m
}

async fn connect() -> Result<(Service, Collection), String> {
    let service = Service::new()
        .await
        .map_err(|e| format!("cannot reach Secret Service: {e}"))?;
    let collection = service
        .default_collection()
        .await
        .map_err(|e| format!("cannot open default collection: {e}"))?;
    Ok((service, collection))
}

async fn store(service_name: &str, account: &str, secret: &str) -> Result<(), String> {
    let (_svc, collection) = connect().await?;
    let label = format!("{service_name}/{account}");
    collection
        .create_item(
            &label,
            &attrs(service_name, account),
            Secret::text(secret),
            true,
            None,
        )
        .await
        .map_err(|e| format!("store failed: {e}"))?;
    println!("stored {label}");
    Ok(())
}

async fn get(service_name: &str, account: &str) -> Result<(), String> {
    let (_svc, collection) = connect().await?;
    let items = collection
        .search_items(&attrs(service_name, account))
        .await
        .map_err(|e| format!("search failed: {e}"))?;
    let item = items
        .into_iter()
        .next()
        .ok_or_else(|| format!("no secret for {service_name}/{account}"))?;
    let secret = item
        .secret()
        .await
        .map_err(|e| format!("cannot read secret: {e}"))?;
    print!("{}", String::from_utf8_lossy(secret.as_bytes()));
    Ok(())
}

async fn list(service_filter: Option<&str>) -> Result<(), String> {
    let (_svc, collection) = connect().await?;
    let items = collection
        .items()
        .await
        .map_err(|e| format!("list failed: {e}"))?;
    for item in items {
        if let Ok(attrs) = item.attributes().await {
            let svc = attrs.get("service").cloned().unwrap_or_default();
            if let Some(f) = service_filter {
                if svc != f {
                    continue;
                }
            }
            let label = item.label().await.unwrap_or_else(|_| "?".into());
            println!(
                "{label}\tservice={} account={}",
                svc,
                attrs.get("account").cloned().unwrap_or_default()
            );
        }
    }
    Ok(())
}

async fn delete(service_name: &str, account: &str) -> Result<(), String> {
    let (_svc, collection) = connect().await?;
    let items = collection
        .search_items(&attrs(service_name, account))
        .await
        .map_err(|e| format!("search failed: {e}"))?;
    let mut found = false;
    for item in items {
        item.delete(None)
            .await
            .map_err(|e| format!("delete failed: {e}"))?;
        found = true;
    }
    if !found {
        return Err(format!("no secret for {service_name}/{account}"));
    }
    println!("deleted {service_name}/{account}");
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("store") => {
            let service = args
                .next()
                .ok_or_else(|| "store requires <service> <account> [secret|-]".to_string())?;
            let account = args
                .next()
                .ok_or_else(|| "store requires <service> <account> [secret|-]".to_string())?;
            let rest: Vec<String> = args.collect();
            let secret = if rest.first().map(String::as_str) == Some("-") {
                let mut buf = String::new();
                io::stdin()
                    .read_to_string(&mut buf)
                    .map_err(|e| format!("stdin read failed: {e}"))?;
                buf
            } else {
                rest.join(" ")
            };
            if secret.is_empty() {
                return Err("store requires a non-empty secret or '-' for stdin".into());
            }
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("runtime init failed: {e}"))?
                .block_on(store(&service, &account, &secret))
        }
        Some("get") => {
            let service = args
                .next()
                .ok_or_else(|| "get requires <service> <account>".to_string())?;
            let account = args
                .next()
                .ok_or_else(|| "get requires <service> <account>".to_string())?;
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("runtime init failed: {e}"))?
                .block_on(get(&service, &account))
        }
        Some("list") => {
            let filter = args.next();
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("runtime init failed: {e}"))?
                .block_on(list(filter.as_deref()))
        }
        Some("delete") => {
            let service = args
                .next()
                .ok_or_else(|| "delete requires <service> <account>".to_string())?;
            let account = args
                .next()
                .ok_or_else(|| "delete requires <service> <account>".to_string())?;
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("runtime init failed: {e}"))?
                .block_on(delete(&service, &account))
        }
        Some("--help") | Some("-h") | Some("help") => {
            print!("{USAGE}");
            Ok(())
        }
        Some("--version") | Some("-V") => {
            println!("{VERSION}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command '{other}'\n\n{USAGE}")),
        None => {
            print!("{USAGE}");
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sigmaos-keyring: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oo7::AsAttributes;

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    #[test]
    fn attrs_builds_service_account_map() {
        let a = attrs("github", "alice");
        assert_eq!(a.get("service").map(String::as_str), Some("github"));
        assert_eq!(a.get("account").map(String::as_str), Some("alice"));
    }

    #[test]
    fn attrs_roundtrips_through_as_attributes() {
        let a = attrs("svc", "acct");
        let back = a.as_attributes();
        assert_eq!(back.get("service").map(String::as_str), Some("svc"));
        assert_eq!(back.get("account").map(String::as_str), Some("acct"));
    }

    #[test]
    fn secret_text_preserves_bytes() {
        let s = Secret::text("hunter2\nwith newline");
        assert_eq!(s.as_bytes(), b"hunter2\nwith newline");
    }

    #[test]
    fn usage_lists_all_commands() {
        for cmd in ["store", "get", "list", "delete"] {
            assert!(USAGE.contains(cmd), "USAGE missing {cmd}");
        }
    }

    #[test]
    fn runtime_builds() {
        let _ = rt();
    }
}
