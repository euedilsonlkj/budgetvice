//! Measures what each effect of the title costs on this card, while the
//! player stands still: the engine takes changes of the title's settings from
//! `live-switches.txt` beside it while the title runs, and notes how long
//! each frame took in its log.
//!
//! F8 in the title starts it, and ends it early. Every effect is tried
//! between two looks at the settings as they are, twice in all, so that a
//! change of the hour or of the traffic shows as a difference between the two.

use std::fmt::Write as _;
use std::fs;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use crate::system;

/// How long each look takes, and how much of its start does not count: the
/// engine reads the file twice a second, and the picture settles.
const LOOK: Duration = Duration::from_millis(7000);
const SETTLE: Duration = Duration::from_millis(2500);
const ROUNDS: usize = 2;

type Setting = (&'static str, &'static str);

/// What is tried: its name for the player, and the title's settings. Only
/// ones the title takes at once, without making its targets again, and none
/// that asks the card for something a GTX 10 does not have.
const TRIALS: [(&str, &[Setting]); 18] = [
    ("Nada (margem de erro)", &[]),
    ("Sombra do terreno", &[("world_height_shadow_quality", "0")]),
    (
        "Sombra de contato do sol",
        &[("directional_screen_space_shadow_quality", "0")],
    ),
    ("Sombras longas", &[("shadow_long_shadows", "off")]),
    ("Sombra da grama", &[("shadow_grass_shadows", "low")]),
    (
        "Sombra de folhas e vidros",
        &[
            ("shadow_alpha_shadow_quality", "low"),
            ("shadow_alpha_tinted_shadows", "off"),
        ],
    ),
    (
        "Sombras por raio",
        &[
            ("rt_dynamic_shadows", "off"),
            ("rt_lod_light_shadows", "off"),
        ],
    ),
    ("Neblina e raios de luz", &[("volumetrics_quality", "low")]),
    ("Luz da cena", &[("lighting_quality", "low")]),
    ("Luz atravessando folhas", &[("alpha_transmission", "low")]),
    ("Reflexo e oclusão na tela", &[("ssro_sample_count", "1")]),
    (
        "Árvores",
        &[
            ("tree_quality", "low"),
            ("tree_tessellation_enabled", "off"),
        ],
    ),
    ("Distância da grama", &[("grass_lod", "0.5")]),
    ("Distância dos objetos", &[("lod_scale", "0.75")]),
    ("Objetos pequenos", &[("small_cull_threshold", "2")]),
    ("Relevo das superfícies", &[("pom_quality", "low")]),
    (
        "Água",
        &[
            ("water_tessellation_quality", "low"),
            ("water_reflection_ssr", "off"),
        ],
    ),
    (
        "Nitidez das texturas longe",
        &[("tex_lod_scale_global", "1")],
    ),
];

/// What a setting is without the test: as the settings file says, else as the
/// title has it.
fn usual<'a>(settings: &'a str, name: &str) -> &'a str {
    settings
        .lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim())
        .rfind(|value| !value.is_empty())
        .unwrap_or("default")
}

fn lines<'a>(settings: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    settings.fold(String::new(), |mut text, (name, value)| {
        let _ = write!(text, "set.{name}={value}\r\n");
        text
    })
}

/// How long the frames in a piece of the log took, in ms.
fn frames(log: &str) -> Vec<f64> {
    const BEFORE: &str = "frame interval exceeded threshold dt_ms=";
    log.lines()
        .filter_map(|line| line.split_once(BEFORE)?.1.split(' ').next()?.parse().ok())
        .collect()
}

/// The middle one; `None` for too few to tell.
fn middle(mut times: Vec<f64>) -> Option<f64> {
    times.sort_by(f64::total_cmp);
    (times.len() >= 10).then(|| times[times.len() / 2])
}

/// One effect in one round: the frame's time as it is and with the effect
/// turned down, in ms.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    usual: f64,
    tried: f64,
}

impl Seen {
    /// How many more frames a second, in percent.
    fn gain(self) -> f64 {
        (self.usual / self.tried - 1.0) * 100.0
    }
}

/// The table for the player.
fn report(seen: &[Vec<Seen>], ended: &str) -> String {
    let mut out = format!(
        "BudgetVice {}: quanto cada efeito pesa nesta placa\r\n{ended}\r\n\r\n\
         Ganho de FPS ao reduzir o efeito, em cada volta. Diferenças menores que a da linha \"Nada\" não contam.\r\n\r\n",
        env!("CARGO_PKG_VERSION")
    );
    let mut order: Vec<usize> = (0..seen.len()).filter(|&i| !seen[i].is_empty()).collect();
    let mean = |i: usize| seen[i].iter().map(|s| s.gain()).sum::<f64>() / seen[i].len() as f64;
    order.sort_by(|&a, &b| mean(b).total_cmp(&mean(a)));
    for i in order {
        let each = seen[i]
            .iter()
            .map(|s| {
                format!(
                    "{:+.1}% ({:.1} -> {:.1} FPS)",
                    s.gain(),
                    1000.0 / s.usual,
                    1000.0 / s.tried
                )
            })
            .collect::<Vec<_>>()
            .join("   ");
        let _ = write!(out, "{:<28} {each}\r\n", TRIALS[i].0);
    }
    out
}

/// The files a test needs.
pub struct Test {
    /// `live-switches.txt` beside the engine.
    pub switches: PathBuf,
    pub settings: PathBuf,
    pub log: PathBuf,
    pub report: PathBuf,
}

impl Test {
    /// Written beside and moved there, so that the engine never reads half.
    fn ask(&self, text: &str) {
        let new = self.switches.with_extension("new");
        let _ = fs::write(&new, text).and_then(|()| fs::rename(&new, &self.switches));
    }

    fn length(&self) -> u64 {
        fs::metadata(&self.log).map_or(0, |m| m.len())
    }

    fn since(&self, from: u64) -> String {
        let mut bytes = Vec::new();
        let _ = fs::File::open(&self.log).and_then(|mut log| {
            log.seek(SeekFrom::Start(from))?;
            log.read_to_end(&mut bytes)
        });
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// Waits for F8 in the window of `process` until `over` is set, and runs
    /// the test each time.
    pub fn wait(&self, process: u32, over: &AtomicBool) {
        // What a test before left there is not to be taken up.
        let _ = fs::remove_file(&self.switches);
        let mut was = true;
        while !over.load(SeqCst) {
            let down = system::test_key(process);
            if down && !was {
                self.run(process, over);
                was = true;
            } else {
                was = down;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn run(&self, process: u32, over: &AtomicBool) {
        let settings = fs::read_to_string(&self.settings).unwrap_or_default();
        let back = |trial: &[Setting]| {
            lines(
                trial
                    .iter()
                    .map(|&(name, _)| (name, usual(&settings, name))),
            )
        };
        system::beep(false);
        let mut seen: Vec<Vec<Seen>> = vec![Vec::new(); TRIALS.len()];
        let mut released = false;
        // One look; `None` once the test is over, for good or by F8.
        let mut look = |ask: &str| -> Option<Option<f64>> {
            self.ask(ask);
            let start = Instant::now();
            let mut from = None;
            while start.elapsed() < LOOK {
                std::thread::sleep(Duration::from_millis(50));
                if from.is_none() && start.elapsed() >= SETTLE {
                    from = Some(self.length());
                }
                let down = system::test_key(process);
                if over.load(SeqCst) || down && released {
                    return None;
                }
                released |= !down;
            }
            Some(middle(frames(&self.since(from?))))
        };
        let mut ended = "Teste completo.";
        let mut before = look("");
        'rounds: for _ in 0..ROUNDS {
            for (i, (_, trial)) in TRIALS.iter().enumerate() {
                let tried = before.and_then(|_| look(&lines(trial.iter().copied())));
                let after = tried.and_then(|_| look(&back(trial)));
                let (Some(b), Some(t), Some(a)) = (before, tried, after) else {
                    self.ask(&back(trial));
                    ended = "Teste interrompido antes do fim.";
                    break 'rounds;
                };
                if let (Some(b), Some(t), Some(a)) = (b, t, a) {
                    seen[i].push(Seen {
                        usual: (a + b) / 2.0,
                        tried: t,
                    });
                }
                before = after;
                // Kept from the first on: what was seen survives a crash.
                let _ = fs::write(&self.report, report(&seen, "Teste em andamento."));
            }
        }
        let _ = fs::write(&self.report, report(&seen, ended));
        system::beep(true);
    }
}

/// Whether the program lies in a folder that is sent to the cloud.
pub fn in_the_cloud(root: &Path) -> bool {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .into_iter()
        .filter_map(std::env::var_os)
        .any(|cloud| within(root, Path::new(&cloud)))
}

fn within(root: &Path, cloud: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().to_lowercase();
    !cloud.as_os_str().is_empty() && Path::new(&plain(root)).starts_with(plain(cloud))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_go_back_to_what_the_player_has() {
        let file = "; x\r\n[untested]\r\ntex_lod_scale_global = 1.5\r\nshadow_long_shadows=on\r\nlod_scale =\r\n";
        assert_eq!(usual(file, "tex_lod_scale_global"), "1.5");
        assert_eq!(usual(file, "shadow_long_shadows"), "on");
        assert_eq!(usual(file, "lod_scale"), "default");
        assert_eq!(usual(file, "grass_lod"), "default");
        assert_eq!(
            lines([("a", "1"), ("b", "default")].into_iter()),
            "set.a=1\r\nset.b=default\r\n"
        );
    }

    #[test]
    fn the_time_of_a_frame_is_read_from_the_log() {
        let line = "2026-12-31T19:32:43.288972Z  WARN larp_gpu::host: hitch: frame interval exceeded threshold dt_ms=87.4 present_ms=0.0";
        let log = format!("cut off\n{line}\nhitch: 87.4 ms between presents\n{line}");
        assert_eq!(frames(&log), [87.4, 87.4]);
        assert_eq!(middle(vec![1.0; 9]), None);
        let mut many = vec![70.0; 20];
        many.extend([900.0, 5.0]);
        assert_eq!(middle(many), Some(70.0));
    }

    #[test]
    fn the_effect_that_costs_most_comes_first() {
        let mut seen = vec![Vec::new(); TRIALS.len()];
        let of = |usual, tried| Seen { usual, tried };
        seen[0] = vec![of(80.0, 80.0)];
        seen[1] = vec![of(80.0, 64.0), of(80.0, 64.0)];
        let text = report(&seen, "Teste completo.");
        assert!((of(80.0, 64.0).gain() - 25.0).abs() < 1e-9);
        assert!(text.find(TRIALS[1].0) < text.find(TRIALS[0].0));
        assert!(text.contains("+25.0% (12.5 -> 15.6 FPS)"));
        assert!(!text.contains(TRIALS[2].0));
    }

    #[test]
    fn no_setting_is_tried_twice() {
        let all: Vec<_> = TRIALS.iter().flat_map(|(_, t)| *t).map(|s| s.0).collect();
        for (i, name) in all.iter().enumerate() {
            assert!(!all[..i].contains(name), "{name}");
        }
    }

    #[test]
    fn a_folder_of_the_cloud_is_known() {
        let cloud = Path::new(r"C:\Users\E\OneDrive");
        assert!(within(Path::new(r"c:\users\e\onedrive\Desktop\B"), cloud));
        assert!(!within(Path::new(r"C:\Users\E\OneDrive2\B"), cloud));
        assert!(!within(Path::new(r"C:\B"), Path::new("")));
    }
}
