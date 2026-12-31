//! What happens after Play, on a thread of its own: the driver's limit, the
//! shaders, the title, and what to say when one of them went wrong.

use std::collections::VecDeque;
use std::io;
use std::path::Path;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

use crate::choices::Choices;
use crate::engine::{self, Folders, Progress};
use crate::system::{self, Together};

/// What the window is told while it waits.
pub enum News {
    /// What is being done, and how much of it is; `None` while nobody knows.
    Doing(String, Option<(u64, u64)>),
    /// The driver's limit was not raised, and is not to be asked for again.
    DeclinedAdmin,
    /// The title's window is there.
    Playing,
}

pub enum End {
    /// The player stopped it before the title was there.
    Stopped,
    /// The title was left the normal way.
    Quit,
    /// What went wrong, and whether the log may tell more.
    Failed(String, bool),
}

/// The room the prepared shaders and what a first drive adds need, with some to spare.
const ROOM: u64 = 20 << 30;

const LIMIT: &str = "O driver da NVIDIA reserva pouco espaço para os shaders de um jogo, e este pode fechar quando \
ele enche. O BudgetVice pode aumentar esse limite só para o motor dele (vodka.exe). É feito uma vez, e o Windows vai \
pedir permissão de administrador.\n\nAumentar agora?";

const DRIVER: &str = "A placa de vídeo ou o driver mudou desde que os shaders foram preparados, então eles precisam ser \
compilados de novo. Leva uns 15 minutos. Sem isso o jogo trava mais por um tempo.\n\nFazer agora?";

pub struct Start<'a> {
    pub at: &'a Folders,
    pub choices: Choices,
    pub card: String,
    /// Set by the window when the player wants to stop.
    pub stop: &'a AtomicBool,
    /// What the window ends at the same time.
    pub preparing: &'a Together,
    pub tell: &'a dyn Fn(News),
    /// Asks the player a question; true for yes.
    pub ask: &'a dyn Fn(&str) -> bool,
    /// Runs the engine with this argument and administrator rights.
    pub elevate: &'a dyn Fn(&str) -> Option<u32>,
}

impl Start<'_> {
    pub fn run(self) -> End {
        self.steps().unwrap_or_else(|error| {
            End::Failed(
                format!("Não foi possível iniciar o motor.\n\n{error}"),
                false,
            )
        })
    }

    fn steps(&self) -> io::Result<End> {
        let stopped = || self.stop.load(SeqCst);
        self.doing("Iniciando…", None);
        let limited = !self.choices.declined_admin && self.at.driver_limit() == Some(2);
        // Asked once: neither a no nor a driver that refuses changes by
        // asking again.
        if limited && !stopped() && (!(self.ask)(LIMIT) || (self.elevate)("nvprofile") != Some(0)) {
            (self.tell)(News::DeclinedAdmin);
        }
        let choices = &self.choices;
        let wanted = self.at.prepared_for(choices, &self.card);
        let wanted = wanted.as_deref();
        if stopped() {
            return Ok(End::Stopped);
        }
        // The first preparation cannot be left out: parts of the world would
        // be missing. After a new driver nothing is, so the player may choose.
        let ready = self.at.is_prepared(choices, wanted)
            || self.at.needs_only_the_driver(choices, wanted) && !(self.ask)(DRIVER);
        if !ready && let Some(end) = self.prepare(wanted)? {
            return Ok(end);
        }
        if stopped() {
            return Ok(End::Stopped);
        }
        self.play()
    }

    fn doing(&self, what: &str, share: Option<(u64, u64)>) {
        (self.tell)(News::Doing(what.to_owned(), share));
    }

    /// Prepares the shaders; how it ends if the title is not to be started.
    fn prepare(&self, wanted: Option<&str>) -> io::Result<Option<End>> {
        let free = system::free_space(&self.at.cache(&self.choices)).unwrap_or(u64::MAX);
        if !self.at.has_begun(&self.choices) && free < ROOM {
            let question = format!(
                "Só há {} GB livres neste disco. Os shaders preparados do jogo precisam de até {} GB.\n\nContinuar mesmo assim?",
                free >> 30,
                ROOM >> 30
            );
            if !(self.ask)(&question) {
                return Ok(Some(End::Stopped));
            }
        }
        const FIRST: &str = "Lendo os shaders nos arquivos do jogo…";
        self.doing(FIRST, None);
        let child = self.at.prepare(&self.choices)?;
        self.preparing.add(&child);
        if self.stop.load(SeqCst) {
            self.preparing.end();
        }
        let mut pace = Pace::default();
        let log = self.at.preparation();
        let code = engine::follow(child, &log, |progress| match progress {
            Progress::Reading(files) => self.doing(&format!("{FIRST} {files} até agora"), None),
            Progress::Shaders(done, total) => {
                let left = pace
                    .left(Instant::now(), done, total)
                    .map(|t| format!(", falta {t}"))
                    .unwrap_or_default();
                let text = format!(
                    "Preparando shaders: {done} de {total}{left}. Só na primeira vez e depois de atualizações."
                );
                self.doing(&text, Some((done, total)));
            }
        })?;
        if self.stop.load(SeqCst) {
            return Ok(Some(End::Stopped));
        }
        if code == 0 {
            if let Some(key) = wanted {
                self.at.note_prepared(&self.choices, key)?;
            }
            return Ok(None);
        }
        let question = format!(
            "Nem todos os shaders puderam ser preparados (código {code:#x}).{}\n\nO próximo início continua daqui. O \
             arquivo prepare.log, na pasta logs, tem os detalhes.\n\nJogar mesmo assim? Partes do mundo podem faltar \
             por um tempo.",
            because(&log)
        );
        Ok(if (self.ask)(&question) {
            None
        } else {
            Some(End::Stopped)
        })
    }

    fn play(&self) -> io::Result<End> {
        self.doing("Abrindo o jogo. Pode levar um minuto…", None);
        // SAFETY: only lets a window of another process, the title's, come to
        // the front as ours would.
        unsafe { AllowSetForegroundWindow(u32::MAX) };
        let mut child = self.at.play(&self.choices)?;
        let child_id = child.id();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break Some(status);
            }
            if self.stop.load(SeqCst) {
                stop(&mut child)?;
                return Ok(End::Stopped);
            }
            if system::shows_a_window(child.id()) {
                break None;
            }
            std::thread::sleep(Duration::from_millis(200));
        };
        let failed = |code: i32, played| {
            End::Failed(trouble(code, played) + &because(&self.at.errors()), true)
        };
        if let Some(status) = status {
            return Ok(failed(status.code().unwrap_or(-1), false));
        }
        (self.tell)(News::Playing);
        let over = AtomicBool::new(false);
        let test = self.at.test(&self.choices);
        let ended = std::thread::scope(|threads| {
            if self.choices.tests() {
                threads.spawn(|| test.wait(child_id, &over));
            }
            let ended = child.wait();
            over.store(true, SeqCst);
            ended
        });
        Ok(match ended?.code().unwrap_or(-1) {
            0 => {
                // All of it is in last.log too.
                let _ = std::fs::remove_file(self.at.errors());
                End::Quit
            }
            code => {
                self.at.keep_failure();
                failed(code, true)
            }
        })
    }
}

/// The engine's own reason as a paragraph to add, if it gave one.
fn because(output: &Path) -> String {
    match engine::reason(output) {
        reason if reason.is_empty() => reason,
        reason => format!("\n\n{reason}"),
    }
}

fn stop(child: &mut Child) -> io::Result<()> {
    child.kill()?;
    child.wait().map(drop)
}

/// What to tell the player about a run that ended with this code.
fn trouble(code: i32, played: bool) -> String {
    match code as u32 {
        0x887a_0005..=0x887a_0007 | 0x887a_0020 => {
            "A placa de vídeo parou de responder, e o jogo fechou junto. O seu progresso fica no último salvamento \
             automático.\n\nReinicie o PC antes de jogar de novo. Se acontecer outra vez, tire qualquer overclock e \
             baixe a qualidade da imagem ou as texturas."
                .into()
        }
        0xc000_0135 => "Falta um arquivo do Windows de que o jogo precisa.".into(),
        code if played => format!("O jogo parou de funcionar (código {code:#x})."),
        code => format!("O jogo fechou antes de mostrar uma janela (código {code:#x})."),
    }
}

/// What this PC lacks to run the engine, if anything.
pub fn obstacle(at: &Folders, choices: &Choices) -> Option<(String, Option<&'static str>)> {
    let plain = |text: String| Some((text, None));
    if !at
        .root
        .ancestors()
        .all(|folder| !folder.join(".larp-root").exists())
    {
        return plain("Tire esta pasta de dentro da pasta do código-fonte primeiro: o motor não guarda nada do jogo ali.".into());
    }
    let missing = at.missing();
    if !missing.is_empty() {
        return plain(format!(
            "Faltam estes arquivos na pasta engine:\n\n{}\n\nExtraia o download inteiro em uma pasta só. Se o antivírus \
             os removeu, restaure da quarentena.",
            missing.join("\n")
        ));
    }
    let modern = std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("fma")
        && std::is_x86_feature_detected!("bmi2")
        && std::is_x86_feature_detected!("lzcnt")
        && std::is_x86_feature_detected!("movbe");
    if !modern {
        return plain("Este processador é antigo demais para o motor: ele precisa de AVX2 (Intel desde 2013, AMD desde 2015).".into());
    }
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let library = |name: &str| Path::new(&windows).join("System32").join(name).is_file();
    if !["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"]
        .into_iter()
        .all(library)
    {
        return Some((
            "Falta o Visual C++ da Microsoft. É gratuito, e muitos jogos precisam dele.\n\nAbrir o download da Microsoft \
             agora?"
                .into(),
            Some("https://aka.ms/vs/17/release/vc_redist.x64.exe"),
        ));
    }
    if !engine::has_game(&choices.game) {
        return plain(format!(
            "Não há {} em\n{}",
            engine::GAME,
            choices.game.display()
        ));
    }
    None
}

/// How fast the shaders were done in the last two minutes, for a guess at
/// what is left.
#[derive(Default)]
struct Pace(VecDeque<(Instant, u64)>);

impl Pace {
    fn left(&mut self, now: Instant, done: u64, total: u64) -> Option<String> {
        self.0.push_back((now, done));
        while self.0.len() > 2 && now - self.0[1].0 > Duration::from_secs(120) {
            self.0.pop_front();
        }
        let &(since, before) = self.0.front()?;
        let took = (now - since).as_secs_f64();
        if took < 20.0 || done <= before {
            return None;
        }
        let minutes = took / (done - before) as f64 * total.saturating_sub(done) as f64 / 60.0;
        Some(match minutes.ceil() as u64 {
            0 | 1 => "cerca de 1 minuto".into(),
            m => format!("cerca de {m} minutos"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_follows_the_last_two_minutes() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut pace = Pace::default();
        assert_eq!(pace.left(at(0), 0, 25_985), None);
        assert_eq!(pace.left(at(2), 12_000, 25_985), None);
        // What was there from an earlier try went by at once and is forgotten.
        let mut last = None;
        for s in (4..=600).step_by(2) {
            last = pace.left(at(s), 12_000 + s * 10, 25_985);
        }
        assert_eq!(last.as_deref(), Some("cerca de 14 minutos"));
        assert_eq!(
            pace.left(at(602), 25_980, 25_985).as_deref(),
            Some("cerca de 1 minuto")
        );
    }

    #[test]
    fn each_end_has_its_words() {
        assert!(trouble(0x887a_0005_u32 as i32, true).contains("placa de vídeo"));
        assert!(trouble(0xc000_0005_u32 as i32, true).contains("0xc0000005"));
        assert!(trouble(0, false).contains("antes de mostrar uma janela"));
    }

    #[test]
    fn what_is_missing_is_said_before_anything_is_started() {
        let at = Folders {
            root: std::env::temp_dir().join("vice-nothing-here"),
        };
        let (text, page) = obstacle(&at, &Choices::suggested(None, (1920, 1080))).unwrap();
        assert!(text.contains("vodka.exe") && page.is_none());
    }
}
