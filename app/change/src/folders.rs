//! Lets Windows open folders with our app, for this person only, and puts everything back as it was.
//!
//! Windows looks up what opens a folder in the settings of this person first, and then in those of the PC. We only ever
//! write the first ones. What stood there before is kept next to them, before anything is changed.

use crate::windows::{Setting, drop_key, drop_setting, put_setting, setting, tell_about_kinds};

/// Where Windows keeps what opens what, and where we keep what was there.
const KINDS: &str = r"Software\Classes";
const BEFORE: &str = r"Software\speed.exe\Folders before";

pub struct Folders {
    kinds: String,
    before: String,
    app: String,
}

/// One value: its key below the kinds, its name, and what we want there.
type Wanted = (String, &'static str, String);

impl Folders {
    /// The settings of this person. `app` is the whole path of the program.
    pub fn of_windows(app: &str) -> Folders {
        Folders { kinds: KINDS.into(), before: BEFORE.into(), app: app.into() }
    }

    fn wanted(&self) -> Vec<Wanted> {
        let command = format!("\"{}\" \"%1\"", self.app);
        // Drives are a kind of their own. Some apps ask to "open" a folder, some to "explore" it, most just for what is
        // usual. Things like the recycle bin or the settings are of another kind, and stay with Windows.
        ["Directory", "Drive"].into_iter().flat_map(|kind| {
            [
                (format!(r"{kind}\shell\open\command"), "", command.clone()),
                (format!(r"{kind}\shell\explore\command"), "", command.clone()),
                // Not a second line in the menu of a folder.
                (format!(r"{kind}\shell\explore"), "ProgrammaticAccessOnly", String::new()),
                (format!(r"{kind}\shell"), "", "open".into()),
            ]
        }).collect()
    }

    fn real(&self, wanted: &Wanted) -> String {
        format!(r"{}\{}", self.kinds, wanted.0)
    }

    /// Where the value that was there before is kept, together with what we wrote over it.
    fn kept(&self, n: usize) -> String {
        format!(r"{}\{n}", self.before)
    }

    /// Whether folders open with exactly this app now.
    pub fn is_on(&self) -> bool {
        self.wanted().iter().all(|w| setting(&self.real(w), w.1).is_some_and(|now| now.is(&w.2)))
    }

    /// Whether anything of ours is still written there, maybe from another copy of the app.
    pub fn is_left(&self) -> bool {
        (0..self.wanted().len()).any(|n| setting(&self.kept(n), "ours").is_some())
    }

    /// All of it or nothing.
    pub fn put_on(&self) -> bool {
        let done = self.wanted().iter().enumerate().all(|(n, w)| {
            let (real, kept) = (self.real(w), self.kept(n));
            let now = setting(&real, w.1);
            // If it is still ours, the one from before was kept already. If another app took it over since, that is the
            // one to go back to.
            let still_ours = setting(&kept, "ours").is_some_and(|ours| now.as_ref() == Some(&ours));
            let noted = still_ours || match &now {
                Some(was) => put_setting(&kept, "before", was),
                None => drop_setting(&kept, "before"),
            };
            let ours = Setting::text(&w.2);
            noted && put_setting(&kept, "ours", &ours) && put_setting(&real, w.1, &ours)
        });
        if !done {
            self.put_off();
        }
        self.tell();
        done
    }

    fn tell(&self) {
        // Nobody needs to know about made-up settings.
        if self.kinds == KINDS {
            tell_about_kinds();
        }
    }

    /// Everything as it was. What another app has written since then is left alone.
    pub fn put_off(&self) -> bool {
        let wanted = self.wanted();
        let mut done = true;
        for (n, w) in wanted.iter().enumerate() {
            let (real, kept) = (self.real(w), self.kept(n));
            let Some(ours) = setting(&kept, "ours") else { continue };
            let back = setting(&real, w.1).as_ref() != Some(&ours) || match setting(&kept, "before") {
                Some(was) => put_setting(&real, w.1, &was),
                None => drop_setting(&real, w.1),
            };
            // Without it nobody would know any more what was there.
            done &= back && drop_setting(&kept, "before") && drop_setting(&kept, "ours");
            drop_key(&kept);
        }
        drop_key(&self.before);
        // Only what is empty goes, from the inside out.
        for kind in ["Directory", "Drive"] {
            for key in [r"\shell\open\command", r"\shell\open", r"\shell\explore\command", r"\shell\explore", r"\shell", ""] {
                drop_key(&format!(r"{}\{kind}{key}", self.kinds));
            }
        }
        self.tell();
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only in made-up settings: nothing here touches those that Windows uses.
    #[test]
    fn on_and_off_again() {
        let room = format!(r"Software\speed.exe test {}", std::process::id());
        let of = |app: &str| Folders { kinds: format!(r"{room}\Classes"), before: format!(r"{room}\Before"), app: app.into() };
        let ours = of(r"C:\Apps\speed files.exe");
        let key = |text: &str| format!(r"{room}\Classes\{text}");
        let open = key(r"Directory\shell\open\command");
        let read = |key: &str| setting(key, "");

        // Nothing was there, and nothing is there afterwards.
        assert!(!ours.is_on() && !ours.is_left() && ours.put_off());
        assert!(ours.put_on() && ours.is_on() && ours.is_left());
        assert!(read(&open).unwrap().is(r#""C:\Apps\speed files.exe" "%1""#));
        assert!(read(&key(r"Drive\shell")).unwrap().is("open"));
        assert!(ours.put_off() && !ours.is_on() && !ours.is_left());
        // Not even an empty key.
        assert!(!drop_key(&key("Directory")) && !drop_key(&key("Drive")) && !drop_key(&format!(r"{room}\Before")));

        // Another app was there. It comes back, exactly as it was, even after the app of ours went to another folder.
        let theirs = Setting::with_kind(2, r#"%ProgramFiles%\other.exe "%1""#);
        assert!(put_setting(&open, "", &theirs) && put_setting(&key("Directory"), "note", &Setting::text("theirs")));
        let moved = of(r"D:\speed files.exe");
        assert!(ours.put_on() && moved.put_on() && moved.is_on() && !ours.is_on());
        assert!(moved.put_off() && read(&open).as_ref() == Some(&theirs));
        assert!(read(&key(r"Directory\shell")).is_none() && setting(&key("Directory"), "note").is_some());

        // Somebody else took over while ours was on. Then theirs stays.
        assert!(ours.put_on() && put_setting(&open, "", &Setting::text("later.exe")));
        assert!(!ours.is_on() && ours.is_left());
        assert!(ours.put_off() && read(&open).unwrap().is("later.exe") && !ours.is_left());

        assert!(drop_setting(&open, "") && drop_setting(&key("Directory"), "note"));
        for key in [open, key(r"Directory\shell\open"), key(r"Directory\shell"), key("Directory"), format!(r"{room}\Classes"), room.clone()] {
            assert!(drop_key(&key), "{key}");
        }
    }
}
