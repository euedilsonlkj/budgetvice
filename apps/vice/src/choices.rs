//! What the window asks, and `vice.ini`, which remembers the answers.

use std::fmt::Write;
use std::path::PathBuf;

/// One question with a fixed set of answers.
pub struct Question {
    /// Its name in `vice.ini`.
    pub key: &'static str,
    pub label: &'static str,
    /// Shown below the questions while this one is selected.
    pub hint: &'static str,
    pub answers: &'static [Answer],
}

pub struct Answer {
    /// As `vice.ini` has it.
    pub name: &'static str,
    /// As the window shows it.
    pub text: &'static str,
    /// The engine's switches it stands for.
    pub switches: &'static [(&'static str, &'static str)],
}

const fn answer(
    name: &'static str,
    text: &'static str,
    switches: &'static [(&'static str, &'static str)],
) -> Answer {
    Answer {
        name,
        text,
        switches,
    }
}

const TEXTURES: usize = 2;
/// Where the test is in [`QUESTIONS`].
const TEST: usize = 6;

pub static QUESTIONS: [Question; 7] = [
    Question {
        key: "quality",
        label: "Qualidade da imagem",
        hint: "Quanto da resolução é desenhado de verdade; o FSR completa o resto. Menor é mais rápido e menos nítido.",
        answers: &[
            answer("best", "Máxima", &[("LARP_UPSCALER_SCALE", "1.0")]),
            answer(
                "high",
                "Alta (recomendada)",
                &[("LARP_UPSCALER_SCALE", "0.8")],
            ),
            answer("medium", "Média", &[("LARP_UPSCALER_SCALE", "0.667")]),
            answer("low", "Baixa", &[("LARP_UPSCALER_SCALE", "0.5")]),
        ],
    },
    Question {
        key: "frames",
        label: "Geração de quadros",
        hint: "Cria imagens entre as reais. O jogo parece mais fluido e responde um pouco depois.",
        answers: &[
            answer("off", "Desligada", &[("LARP_FRAME_GENERATION", "off")]),
            answer("2x", "2x (recomendada)", &[("LARP_FRAME_GENERATION", "2x")]),
        ],
    },
    Question {
        key: "textures",
        label: "Texturas",
        hint: "Mais do que a memória da placa aguenta faz o jogo travar.",
        answers: &[
            answer(
                "high",
                "Alta (placas de 8 GB)",
                &[("LARP_TEXTURE_DETAIL", "0")],
            ),
            answer(
                "medium",
                "Média (placas de 6 GB)",
                &[("LARP_TEXTURE_DETAIL", "1")],
            ),
            answer(
                "low",
                "Baixa (placas de 4 GB)",
                &[("LARP_TEXTURE_DETAIL", "2")],
            ),
        ],
    },
    Question {
        key: "shadows",
        label: "Sombras",
        hint: "Só perto é mais rápido, mas as sombras distantes somem.",
        answers: &[
            answer(
                "all",
                "Todas (recomendado)",
                &[("LARP_SKIP_SHADOW_MESH", "0")],
            ),
            answer("near", "Só perto", &[("LARP_SKIP_SHADOW_MESH", "keep=1")]),
        ],
    },
    Question {
        key: "crowds",
        label: "Trânsito e pessoas",
        hint: "Menos alivia o processador, principalmente na cidade.",
        answers: &[
            answer(
                "fewer",
                "Menos (recomendado)",
                &[
                    ("LARP_CROWD_DENSITY", "0.45"),
                    ("LARP_TRAFFIC_DENSITY", "0.45"),
                ],
            ),
            answer("all", "Tudo", &[]),
        ],
    },
    Question {
        key: "screen",
        label: "Tela",
        hint: "Alt+Enter troca entre as duas durante o jogo.",
        answers: &[
            answer("full", "Tela cheia", &[("LARP_DISPLAY_MODE", "borderless")]),
            answer("window", "Janela", &[("LARP_DISPLAY_MODE", "windowed")]),
        ],
    },
    Question {
        key: "test",
        label: "Teste de FPS",
        hint: "Pare na rua e aperte F8: em 9 minutos, mede quanto cada efeito pesa na sua placa.",
        answers: &[
            answer("off", "Desligado", &[("LARP_HITCH_MS", "150")]),
            answer(
                "on",
                "Ligado (F8 durante o jogo)",
                &[("LARP_HITCH_MS", "1"), ("LARP_LIVE_SWITCHES", "1")],
            ),
        ],
    },
];

pub type Size = (u32, u32);

/// The resolutions the engine takes, smallest first.
const SIZES: [Size; 24] = [
    (1280, 720),
    (1280, 800),
    (1280, 960),
    (1440, 900),
    (1600, 900),
    (1440, 1080),
    (1664, 936),
    (1680, 1050),
    (1600, 1200),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2160, 1440),
    (2560, 1440),
    (2560, 1600),
    (3840, 1080),
    (3440, 1440),
    (2880, 1800),
    (2880, 1920),
    (3840, 1600),
    (3840, 2160),
    (5120, 1440),
    (3840, 2400),
    (5120, 2160),
];

/// The resolutions to offer: those of the screen's shape, else those of a
/// 16:9 one. They may be larger than the screen: the picture is then scaled
/// down to it, which looks calmer.
pub fn sizes(screen: Size) -> Vec<Size> {
    let shape = |(w, h): Size| f64::from(w) / f64::from(h.max(1));
    let of = |wanted: f64| -> Vec<Size> {
        SIZES
            .into_iter()
            .filter(|&s| (shape(s) / wanted - 1.0).abs() < 0.03)
            .collect()
    };
    let own = of(shape(screen));
    if own.is_empty() { of(16.0 / 9.0) } else { own }
}

/// A resolution as text, such as `1920x1080`, if the engine takes it.
pub fn size(text: &str) -> Option<Size> {
    let (w, h) = text.split_once(['x', 'X'])?;
    let size = (w.trim().parse().ok()?, h.trim().parse().ok()?);
    SIZES.contains(&size).then_some(size)
}

/// The names and values in the text of `vice.ini`.
fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with([';', '#', '[']))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
}

/// The engine switches among them.
pub fn extras(text: &str) -> Vec<(String, String)> {
    let own = |key: &str| {
        key.get(..5)
            .is_some_and(|k| k.eq_ignore_ascii_case("LARP_"))
    };
    lines(text)
        .filter(|(key, _)| own(key))
        .map(|(key, value)| (key.to_ascii_uppercase(), value.to_owned()))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    /// The folder with the title's program; empty until it is chosen.
    pub game: PathBuf,
    pub size: Size,
    /// For each of [`QUESTIONS`], which of its answers.
    pub answers: [usize; QUESTIONS.len()],
    /// The one request for administrator rights was turned down.
    pub declined_admin: bool,
    /// Engine switches the player added to `vice.ini`, in its order.
    pub extras: Vec<(String, String)>,
}

impl Choices {
    /// What the window starts with: the settings tested on a 6 GB card, with
    /// lighter or heavier textures and resolution for cards of another size.
    pub fn suggested(card_gib: Option<f64>, screen: Size) -> Self {
        let (textures, pixels) = match card_gib {
            Some(g) if g < 4.5 => (2, 1280 * 720),
            Some(g) if g > 7.5 => (0, 1920 * 1080),
            _ => (1, 1664 * 936),
        };
        let offered = sizes(screen);
        let size = offered
            .iter()
            .rev()
            .find(|(w, h)| w * h <= pixels)
            .or(offered.first());
        let mut answers = [1, 1, 1, 0, 0, 0, 0];
        answers[TEXTURES] = textures;
        Self {
            game: PathBuf::new(),
            size: size.copied().unwrap_or((1664, 936)),
            answers,
            declined_admin: false,
            extras: Vec::new(),
        }
    }

    /// The answers `vice.ini` holds; `self`'s where it has none, or none that
    /// is known.
    pub fn with(mut self, text: &str) -> Self {
        self.extras = extras(text);
        for (key, value) in lines(text) {
            match key {
                "game" => self.game = value.into(),
                "resolution" => self.size = size(value).unwrap_or(self.size),
                // Off at every start: it is for one evening, and fills the log.
                "test" => {}
                "declined_admin" => self.declined_admin = value == "yes",
                _ => {
                    let answer = QUESTIONS.iter().position(|q| q.key == key).and_then(|q| {
                        let known = QUESTIONS[q].answers.iter();
                        known
                            .into_iter()
                            .position(|a| a.name == value)
                            .map(|a| (q, a))
                    });
                    if let Some((q, a)) = answer {
                        self.answers[q] = a;
                    }
                }
            }
        }
        self
    }

    /// Whether the effects are to be measured in this run.
    pub fn tests(&self) -> bool {
        self.answers[TEST] == 1
    }

    /// The text of `vice.ini`.
    pub fn text(&self) -> String {
        let mut out =
            String::from("; What vice.exe asked last time. Delete this file to start over.\r\n");
        let _ = write!(out, "game = {}\r\n", self.game.display());
        let _ = write!(out, "resolution = {}x{}\r\n", self.size.0, self.size.1);
        for (question, &a) in QUESTIONS.iter().zip(&self.answers) {
            let _ = write!(out, "{} = {}\r\n", question.key, question.answers[a].name);
        }
        if self.declined_admin {
            out.push_str("declined_admin = yes\r\n");
        }
        out.push_str("\r\n; Engine switches of your own, one a line: LARP_NAME = value\r\n");
        for (name, value) in &self.extras {
            let _ = write!(out, "{name} = {value}\r\n");
        }
        out
    }

    /// The engine's switches for these answers, without paths and extras.
    pub fn switches(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        QUESTIONS
            .iter()
            .zip(&self.answers)
            .flat_map(|(q, &a)| q.answers[a].switches.iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tested() -> Choices {
        Choices::suggested(Some(6.0), (1920, 1080))
    }

    #[test]
    fn a_6_gb_card_starts_with_the_tested_settings() {
        let c = tested();
        assert_eq!(c.size, (1664, 936));
        let switches: Vec<_> = c.switches().collect();
        for wanted in [
            ("LARP_UPSCALER_SCALE", "0.8"),
            ("LARP_FRAME_GENERATION", "2x"),
            ("LARP_TEXTURE_DETAIL", "1"),
            ("LARP_SKIP_SHADOW_MESH", "0"),
            ("LARP_CROWD_DENSITY", "0.45"),
            ("LARP_TRAFFIC_DENSITY", "0.45"),
            ("LARP_DISPLAY_MODE", "borderless"),
        ] {
            assert!(switches.contains(&wanted), "{wanted:?}");
        }
        assert_eq!(switches.len(), 8);
        assert!(!c.tests());
        assert_eq!(Choices::suggested(None, (1366, 768)), c);
    }

    #[test]
    fn other_cards_and_screens_start_with_something_that_fits() {
        let small = Choices::suggested(Some(4.0), (1920, 1080));
        assert_eq!((small.size, small.answers[TEXTURES]), ((1280, 720), 2));
        let large = Choices::suggested(Some(8.0), (2560, 1440));
        assert_eq!((large.size, large.answers[TEXTURES]), ((1920, 1080), 0));
        assert_eq!(
            Choices::suggested(Some(6.0), (1920, 1200)).size,
            (1440, 900)
        );
        assert_eq!(
            Choices::suggested(Some(6.0), (3440, 1440)).size,
            (2560, 1080)
        );
        assert_eq!(QUESTIONS[TEXTURES].key, "textures");
    }

    #[test]
    fn the_resolutions_have_the_shape_of_the_screen() {
        assert_eq!(
            sizes((1366, 768)),
            [
                (1280, 720),
                (1600, 900),
                (1664, 936),
                (1920, 1080),
                (2560, 1440),
                (3840, 2160)
            ]
        );
        assert_eq!(sizes((1920, 1200)).len(), 7);
        assert_eq!(sizes((1080, 1920)), sizes((1920, 1080)));
        assert_eq!(sizes((0, 0)), sizes((1920, 1080)));
    }

    #[test]
    fn the_file_gives_back_what_was_chosen() {
        let mut c = tested();
        c.game = PathBuf::from(r"D:\Games = mine\Böx [1]; x");
        c.size = (2560, 1440);
        c.answers = [3, 0, 0, 1, 1, 1, 0];
        c.declined_admin = true;
        c.extras = vec![
            ("LARP_FRAME_RATE".into(), "120".into()),
            ("LARP_A".into(), "b = c".into()),
        ];
        assert_eq!(tested().with(&c.text()), c);
        assert_eq!(tested().with(&format!("\u{feff}{}", c.text())), c);
        assert_eq!(tested().with(&tested().text()), tested());
        c.answers[TEST] = 1;
        assert!(c.tests() && !tested().with(&c.text()).tests());
        assert_eq!(QUESTIONS[TEST].key, "test");
    }

    #[test]
    fn nonsense_in_the_file_changes_nothing() {
        let text = "quality = superb\nresolution = 1366x768\nresolution=\nscreen\n=\nLARP\n[x]\n# quality = low\né = 1";
        assert_eq!(tested().with(text), tested());
    }

    #[test]
    fn names_are_unique() {
        for (i, q) in QUESTIONS.iter().enumerate() {
            assert!(QUESTIONS[..i].iter().all(|other| other.key != q.key));
            for (j, a) in q.answers.iter().enumerate() {
                assert!(q.answers[..j].iter().all(|other| other.name != a.name));
            }
        }
    }
}
