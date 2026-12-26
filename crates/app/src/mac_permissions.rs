//! What macOS holds of what this app may do, asked without asking the person; its question, asked when
//! they press; and its settings, opened where they take a yes back.
//!
//! Notices are asked about on a thread of the system's, so what it said last is kept here.

use std::process::Command;
use std::sync::{Mutex, PoisonError};

use block2::RcBlock;
use dry_core::ui::{Language, Word, word};
use dry_core::voice::Can;
use objc2::runtime::Bool;
use objc2_foundation::{NSBundle, NSError};
use objc2_user_notifications::{UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSettings, UNUserNotificationCenter};

use crate::host::{Held, Permission};
use crate::mac_voice::allowed;

/// What the system said last about notices.
static NOTICES: Mutex<Option<UNAuthorizationStatus>> = Mutex::new(None);

pub fn held(permission: Permission, language: &Language) -> Held {
    let heard = |can: Can| match can {
        Can::Ready => Held::Given,
        Can::WillAsk => Held::NotAsked,
        Can::NotHere(why) if why.is_a_refusal() => Held::Refused,
        Can::NotHere(why) => Held::NotHere(why.said(language)),
    };
    match permission {
        Permission::Microphone => heard(allowed::microphone()),
        Permission::Recognition => heard(allowed::recognition()),
        Permission::Notices if !has_notices() => Held::NotHere(language.say(word::PERMISSIONS_NOTICES_NOT_AN_APP).to_string()),
        Permission::Notices => match *NOTICES.lock().unwrap_or_else(PoisonError::into_inner) {
            None => Held::NotTold,
            Some(UNAuthorizationStatus::NotDetermined) => Held::NotAsked,
            Some(UNAuthorizationStatus::Denied) => Held::Refused,
            Some(_) => Held::Given,
        },
        Permission::KeptStorage => Held::Given,
    }
}

/// The system ends a program that asks it about notices and is no app in a folder of its own.
fn has_notices() -> bool {
    crate::alerts::in_a_bundle() && NSBundle::mainBundle().bundleIdentifier().is_some()
}

/// Have the system say again how it is. Its answer about notices comes a moment later.
pub fn look_at_permissions() {
    if !has_notices() {
        return;
    }
    let told = RcBlock::new(|settings: std::ptr::NonNull<UNNotificationSettings>| {
        // SAFETY: the system hands over its settings for as long as this runs.
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        *NOTICES.lock().unwrap_or_else(PoisonError::into_inner) = Some(status);
    });
    UNUserNotificationCenter::currentNotificationCenter().getNotificationSettingsWithCompletionHandler(&told);
}

/// The system's own question. Called only for what `held` says was not asked yet.
pub fn ask_for(permission: Permission) -> Result<(), String> {
    match permission {
        // (The answers are read at the next look: nobody waits for them here.)
        // (Nobody waits for the answer: the page looks again.)
        Permission::Microphone => drop(allowed::ask_for_microphone()),
        Permission::Recognition => allowed::ask_for_recognition(|_| {}),
        Permission::Notices if has_notices() => {
            let answered = RcBlock::new(|_: Bool, _: *mut NSError| look_at_permissions());
            let what = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
            UNUserNotificationCenter::currentNotificationCenter().requestAuthorizationWithOptions_completionHandler(what, &answered);
        }
        Permission::Notices | Permission::KeptStorage => return Err("there is nothing to ask the system for".to_string()),
    }
    Ok(())
}

/// Where the system keeps each in its settings; none for what it does not guard.
fn settings_of(permission: Permission) -> Option<&'static str> {
    match permission {
        Permission::Microphone => Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"),
        Permission::Recognition => Some("x-apple.systempreferences:com.apple.preference.security?Privacy_SpeechRecognition"),
        Permission::Notices => Some("x-apple.systempreferences:com.apple.Notifications-Settings.extension"),
        Permission::KeptStorage => None,
    }
}

pub fn settings_button(permission: Permission) -> Option<Word> {
    settings_of(permission).map(|_| word::PERMISSIONS_OPEN_SETTINGS)
}

pub fn open_settings_of(permission: Permission) -> Result<(), String> {
    let place = settings_of(permission).ok_or("the system has no settings for it")?;
    let mut opened = Command::new("/usr/bin/open").arg(place).spawn().map_err(|problem| format!("the system's settings did not open: {problem}"))?;
    // (Waited for elsewhere, so the program does not stay behind when it has ended.)
    std::thread::spawn(move || opened.wait());
    Ok(())
}

pub fn who_gives(permission: Permission) -> Option<Word> {
    settings_of(permission).map(|_| word::PERMISSIONS_SYSTEM_GIVES)
}
