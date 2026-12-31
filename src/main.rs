#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg_attr(not(target_os = "macos"), path = "portable/desktop.rs")]
mod desktop;
mod model;
mod views;
#[cfg(target_os = "macos")]
mod windows;
use bolo::{
    auth::{self, Cancel, Credentials},
    platform,
    service::{self, Recognizer, Transcript},
};
use desktop::Launch;
#[cfg(target_os = "macos")]
use objc2::{MainThreadMarker, rc::autoreleasepool};
use serde_json::json;
use std::{path::PathBuf, process::ExitCode};
fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    return autoreleasepool(|_| run());
    #[cfg(not(target_os = "macos"))]
    run()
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
                return match service::transcribe(&path, Recognizer::current(), &Cancel::default()) {
                    Ok(Transcript { text, incomplete }) => {
                        if incomplete {
                            eprintln!("Some speech was not recognized.");
                        }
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
        #[cfg(not(target_os = "macos"))]
        "--toggle" => Launch::Toggle,
        "--show-settings" => Launch::Settings,
        "" => Launch::Normal,
        f if f.starts_with("-psn") => Launch::Normal,
        _ => {
            eprintln!(
                "Options: --diagnose, --transcribe FILE, --refresh-auth-check, --show-onboarding, --show-settings, --transcribe-and-paste FILE, --practice-audio FILE"
            );
            #[cfg(not(target_os = "macos"))]
            eprintln!("--toggle starts or stops dictation in the running instance.");
            return 2.into();
        }
    };
    platform::fonts();
    #[cfg(not(target_os = "macos"))]
    if let Err(error) = desktop::run(launch) {
        eprintln!("Bolo: {error}");
        return ExitCode::FAILURE;
    }
    #[cfg(target_os = "macos")]
    desktop::run(launch, MainThreadMarker::new().unwrap());
    ExitCode::SUCCESS
}
