//! Brings the player's saves over from another program of the same family,
//! such as Vodka: they are kept the same way there. Only copies are made; what
//! is there stays as it is.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The title's folder below a data folder.
const TITLE: &str = "7952987A";
/// What belongs together there: the saves, and what the title keeps on them.
/// The settings beside them stay behind: they are the other program's.
const PARTS: [&str; 2] = ["saves", "storage"];
/// Below our data folder once the player was asked, whatever the answer.
const ASKED: &str = "saves-asked.txt";

/// Saves another program has.
#[derive(Debug, PartialEq)]
pub struct Found {
    /// Its data folder.
    pub data: PathBuf,
    pub count: usize,
    pub newest: SystemTime,
}

fn folders(of: &Path) -> Vec<PathBuf> {
    fs::read_dir(of)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .collect()
}

/// The saves in a data folder: `saves\user\configuration\save\v1\manifest`,
/// with only versions that were written to their end.
fn look(data: &Path) -> Option<Found> {
    let mut count = 0;
    let mut newest = None;
    let users = folders(&data.join(TITLE).join("saves"));
    for save in users
        .iter()
        .flat_map(|user| folders(user))
        .flat_map(|configuration| folders(&configuration))
    {
        let written = folders(&save)
            .into_iter()
            .filter(|version| {
                let name = version.file_name().unwrap_or_default().to_string_lossy();
                name.strip_prefix('v')
                    .is_some_and(|n| n.parse::<u64>().is_ok())
            })
            .filter_map(|version| fs::metadata(version.join("manifest")).ok()?.modified().ok())
            .max();
        if written.is_some() {
            count += 1;
            newest = newest.max(written);
        }
    }
    newest.map(|newest| Found {
        data: data.to_owned(),
        count,
        newest,
    })
}

/// Where such programs keep their data: a folder of their own below these, or
/// one more level down, as when a download is unpacked into its own folder.
fn places(root: &Path) -> Vec<PathBuf> {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    let mut all: Vec<PathBuf> = ["APPDATA", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(variable)
        .collect();
    all.extend(variable("USERPROFILE").map(|home| home.join("Downloads")));
    all.extend(root.parent().map(Path::to_owned));
    all
}

fn newest_in(places: &[PathBuf], own: &Path) -> Option<Found> {
    let mut best: Option<Found> = None;
    for program in places.iter().flat_map(|place| folders(place)) {
        for folder in std::iter::once(program.clone()).chain(folders(&program)) {
            let data = folder.join("data");
            if data == own {
                continue;
            }
            if let Some(found) = look(&data)
                && best.as_ref().is_none_or(|b| found.newest > b.newest)
            {
                best = Some(found);
            }
        }
    }
    best
}

/// The newest saves of another program, unless the player was asked before.
/// `root` is the folder of this program and `own` its data folder.
pub fn elsewhere(root: &Path, own: &Path) -> Option<Found> {
    if own.join(ASKED).exists() {
        return None;
    }
    newest_in(&places(root), own)
}

pub fn has_any(own: &Path) -> bool {
    look(own).is_some()
}

pub fn note_asked(own: &Path) -> io::Result<()> {
    fs::create_dir_all(own)?;
    fs::write(
        own.join(ASKED),
        "Apague este arquivo para o BudgetVice perguntar de novo sobre os saves.\r\n",
    )
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let to = to.join(entry.file_name());
        if kind.is_dir() {
            copy(&entry.path(), &to)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

/// Copies these saves into our data folder. What we had is moved to a folder
/// of its own, which is returned; if anything fails it is put back.
pub fn bring(found: &Found, own: &Path) -> io::Result<Option<PathBuf>> {
    let (from, to) = (found.data.join(TITLE), own.join(TITLE));
    let fresh = own.join("saves-new");
    if fresh.exists() {
        fs::remove_dir_all(&fresh)?;
    }
    let new = fresh.join(TITLE);
    for part in PARTS {
        if from.join(part).is_dir() {
            copy(&from.join(part), &new.join(part))?;
        }
    }
    let count = |data: &Path| look(data).map(|found| found.count);
    if count(&fresh) != count(&found.data) || count(&fresh).is_none() {
        fs::remove_dir_all(&fresh)?;
        return Err(io::Error::other(
            "a cópia não ficou igual ao original; feche o outro programa e tente de novo",
        ));
    }

    fs::create_dir_all(&to)?;
    let backup = (1..)
        .map(|n| own.join(format!("saves-backup-{n}")))
        .find(|folder| !folder.exists())
        .expect("one number is free");
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut go = |a: PathBuf, b: PathBuf| -> io::Result<()> {
        fs::rename(&a, &b)?;
        done.push((a, b));
        Ok(())
    };
    let moved = (|| {
        for part in PARTS {
            if !new.join(part).exists() {
                continue;
            }
            if to.join(part).exists() {
                fs::create_dir_all(&backup)?;
                go(to.join(part), backup.join(part))?;
            }
            go(new.join(part), to.join(part))?;
        }
        Ok(())
    })();
    if moved.is_err() {
        for (a, b) in done.iter().rev() {
            let _ = fs::rename(b, a);
        }
    }
    let _ = fs::remove_dir_all(&fresh);
    moved.map(|()| backup.exists().then_some(backup))
}

/// How long ago that was, for the player.
pub fn ago(since: Duration) -> String {
    let some = |n: u64, one: &str, many: &str| match n {
        1 => format!("há 1 {one}"),
        n => format!("há {n} {many}"),
    };
    match since.as_secs() / 60 {
        0 => "agora há pouco".into(),
        m @ 1..60 => some(m, "minuto", "minutos"),
        m @ 60..1440 => some(m / 60, "hora", "horas"),
        m => some(m / 1440, "dia", "dias"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("vice-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self(root)
        }
        fn file(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.0.join(path)).unwrap_or_default()
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const SLOT: &str = r"data\7952987A\saves\0009000000000001\cfg\slot~1";

    fn vodka(t: &Temp, program: &str) {
        t.file(&format!(r"{program}\{SLOT}\v3\manifest"), "m");
        t.file(&format!(r"{program}\{SLOT}\v3\0"), "vodka");
        t.file(&format!(r"{program}\data\7952987A\storage\a\b"), "kept");
        t.file(&format!(r"{program}\data\7952987A\settings.ini"), "theirs");
    }

    #[test]
    fn saves_are_found_one_or_two_folders_down() {
        let t = Temp::new("saves-find");
        let own = t.0.join(r"ours\data");
        assert_eq!(newest_in(std::slice::from_ref(&t.0), &own), None);
        // A version that was not written to its end is no save.
        t.file(&format!(r"half\{SLOT}\v1.new\manifest"), "m");
        assert_eq!(newest_in(std::slice::from_ref(&t.0), &own), None);
        vodka(&t, r"unpacked\vodka");
        let found = newest_in(std::slice::from_ref(&t.0), &own).unwrap();
        assert_eq!(
            (found.count, found.data),
            (1, t.0.join(r"unpacked\vodka\data"))
        );
        // Our own do not count, even when they are newer.
        std::thread::sleep(Duration::from_millis(50));
        vodka(&t, "ours");
        let found = newest_in(std::slice::from_ref(&t.0), &own).unwrap();
        assert_eq!(found.data, t.0.join(r"unpacked\vodka\data"));
    }

    #[test]
    fn saves_are_copied_and_ours_kept_aside() {
        let t = Temp::new("saves-bring");
        let own = t.0.join(r"ours\data");
        vodka(&t, "vodka");
        let found = newest_in(std::slice::from_ref(&t.0), &own).unwrap();
        assert!(!has_any(&own));
        assert_eq!(bring(&found, &own).unwrap(), None);
        assert!(has_any(&own));
        assert_eq!(t.read(&format!(r"ours\{SLOT}\v3\0")), "vodka");
        assert_eq!(t.read(r"ours\data\7952987A\storage\a\b"), "kept");
        assert!(!own.join(r"7952987A\settings.ini").exists());
        assert!(!own.join("saves-new").exists());

        t.file(&format!(r"ours\{SLOT}\v3\0"), "ours");
        t.file(r"ours\data\7952987A\settings.ini", "mine");
        let backup = bring(&found, &own).unwrap().unwrap();
        assert_eq!(backup, own.join("saves-backup-1"));
        assert_eq!(t.read(&format!(r"ours\{SLOT}\v3\0")), "vodka");
        let kept = r"ours\data\saves-backup-1\saves\0009000000000001\cfg\slot~1\v3\0";
        assert_eq!(t.read(kept), "ours");
        assert_eq!(t.read(r"ours\data\7952987A\settings.ini"), "mine");
        // The other program's are as they were.
        assert_eq!(t.read(&format!(r"vodka\{SLOT}\v3\0")), "vodka");
        assert_eq!(t.read(r"vodka\data\7952987A\storage\a\b"), "kept");
        assert_eq!(
            bring(&found, &own).unwrap(),
            Some(own.join("saves-backup-2"))
        );
    }

    #[test]
    fn a_copy_that_fails_changes_nothing() {
        let t = Temp::new("saves-gone");
        let own = t.0.join(r"ours\data");
        vodka(&t, "vodka");
        vodka(&t, "ours");
        t.file(&format!(r"ours\{SLOT}\v3\0"), "ours");
        let found = newest_in(std::slice::from_ref(&t.0), &own).unwrap();
        fs::remove_dir_all(t.0.join("vodka")).unwrap();
        assert!(bring(&found, &own).is_err());
        assert_eq!(t.read(&format!(r"ours\{SLOT}\v3\0")), "ours");
    }

    #[test]
    fn the_player_is_asked_once() {
        let t = Temp::new("saves-asked");
        let own = t.0.join(r"ours\data");
        vodka(&t, "vodka");
        assert!(elsewhere(&t.0.join("ours"), &own).is_some());
        note_asked(&own).unwrap();
        assert_eq!(elsewhere(&t.0.join("ours"), &own), None);
    }

    #[test]
    fn times_are_said_in_words() {
        let say = |minutes: u64| ago(Duration::from_secs(minutes * 60));
        assert_eq!(say(0), "agora há pouco");
        assert_eq!(say(1), "há 1 minuto");
        assert_eq!(say(150), "há 2 horas");
        assert_eq!(say(1440), "há 1 dia");
    }
}
