mod desktop;
mod model;
mod views;
mod windows;
use bolo::{
    auth::{self, Cancel, Credentials},
    platform, service,
};
use desktop::Launch;
use objc2::{MainThreadMarker, rc::autoreleasepool};
use serde_json::json;
use std::{path::PathBuf, process::ExitCode};
fn main() -> ExitCode {
    autoreleasepool(|_| run())
}
fn run() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    let flag = flag.as_deref().and_then(|v| v.to_str()).unwrap_or("");
    let launch = match flag {
        "--diagnose" => {
            let creds = Credentials::load();
            let mut report = json!({"appVersion":platform::version(),"microphone":platform::mic(),"accessibility":platform::accessibility(),"codexCLIAvailable":auth::executable().is_some(),"bundledFonts":platform::fonts(),"authAvailable":creds.is_ok(),"needsRefresh":creds.as_ref().ok().map(Credentials::needs_refresh)});
            if let Err(e) = creds {
                report["authError"] = e.into()
            }
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            return ExitCode::SUCCESS;
        }
        "--refresh-auth-check" => {
            return match auth::refresh(&Cancel::default()) {
                Ok(c) => {
                    println!("{}", json!({"ok":true,"needsRefresh":c.needs_refresh()}));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{}", json!({"ok":false,"error":e}));
                    ExitCode::FAILURE
                }
            };
        }
        "--transcribe" | "--transcribe-and-paste" | "--practice-audio" => {
            let Some(path) = args.next().map(PathBuf::from) else {
                eprintln!("Usage: Bolo {flag} FILE");
                return 2.into();
            };
            if flag == "--transcribe" {
                return match service::transcribe(&path, &Cancel::default()) {
                    Ok(text) => {
                        println!("{text}");
                        ExitCode::SUCCESS
                    }
                    Err(error) => {
                        eprintln!("{error}");
                        ExitCode::FAILURE
                    }
                };
            }
            Launch::Audio(path, flag == "--practice-audio")
        }
        "--show-onboarding" => Launch::Setup,
        "--show-settings" => Launch::Settings,
        "" => Launch::Normal,
        f if f.starts_with("-psn") => Launch::Normal,
        _ => {
            eprintln!(
                "Options: --diagnose, --transcribe FILE, --refresh-auth-check, --show-onboarding, --show-settings, --transcribe-and-paste FILE, --practice-audio FILE"
            );
            return 2.into();
        }
    };
    platform::fonts();
    desktop::run(launch, MainThreadMarker::new().unwrap());
    ExitCode::SUCCESS
}
