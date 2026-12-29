use msedge_tts::tts::{SpeechConfig, client};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy)]
pub struct AccentVoice {
    pub id: &'static str,
    pub name: &'static str,
    pub accent: &'static str,
    pub locale: &'static str,
    pub lang_prefix: &'static str,
    /// Genuine Microsoft Neural Voice identifier (unique voice actor per accent!)
    pub neural_voice: &'static str,
    /// Optional offline Windows SAPI voice name substring
    pub sapi_hint: Option<&'static str>,
}

impl AccentVoice {
    pub fn display_label(&self) -> String {
        format!("{} — {}", self.name, self.accent)
    }
}

/// Every voice is a genuinely distinct Microsoft Neural human voice actor paired with its unique regional accent.
pub const ACCENT_VOICES: &[AccentVoice] = &[
    // Arabic regional neural voices (real distinct Saudi, Egyptian, UAE, Jordanian, Moroccan accents!)
    AccentVoice {
        id: "salman",
        name: "Salman",
        accent: "Saudi Arabic (Male)",
        locale: "ar-SA",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-SA, HamedNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "reem",
        name: "Reem",
        accent: "Saudi Arabic (Female)",
        locale: "ar-SA",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-SA, ZariyahNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "nour",
        name: "Nour",
        accent: "Egyptian Arabic",
        locale: "ar-EG",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-EG, SalmaNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "hamdan",
        name: "Hamdan",
        accent: "Emirati UAE Arabic",
        locale: "ar-AE",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-AE, HamdanNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "fahed",
        name: "Fahed",
        accent: "Kuwaiti Arabic",
        locale: "ar-KW",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-KW, FahedNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "taim",
        name: "Taim",
        accent: "Jordanian Arabic",
        locale: "ar-JO",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-JO, TaimNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "rami",
        name: "Rami",
        accent: "Lebanese Arabic",
        locale: "ar-LB",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-LB, RamiNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "omar",
        name: "Omar",
        accent: "Libyan Arabic",
        locale: "ar-LY",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-LY, OmarNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "jamal",
        name: "Jamal",
        accent: "Moroccan Arabic",
        locale: "ar-MA",
        lang_prefix: "ar",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ar-MA, JamalNeural)",
        sapi_hint: None,
    },
    // English regional neural voices (real distinct Indian, British, American, Australian, Irish, Nigerian, South African!)
    AccentVoice {
        id: "liam",
        name: "Liam",
        accent: "American English (Male)",
        locale: "en-US",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-US, GuyNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "sophia",
        name: "Sophia",
        accent: "American English (Female)",
        locale: "en-US",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-US, AriaNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "oliver",
        name: "Oliver",
        accent: "British English (Male)",
        locale: "en-GB",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-GB, OliverNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "emma",
        name: "Emma",
        accent: "British English (Female)",
        locale: "en-GB",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-GB, HollieNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "rajesh",
        name: "Rajesh",
        accent: "Indian English (Male)",
        locale: "en-IN",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-IN, PrabhatNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "priya",
        name: "Priya",
        accent: "Indian English (Female)",
        locale: "en-IN",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-IN, NeerjaNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "jack",
        name: "Jack",
        accent: "Australian English",
        locale: "en-AU",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-AU, WilliamMultilingualNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "connor",
        name: "Connor",
        accent: "Irish English",
        locale: "en-IE",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-IE, ConnorNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "chidi",
        name: "Chidi",
        accent: "Nigerian English",
        locale: "en-NG",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-NG, AbeoNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "thabo",
        name: "Thabo",
        accent: "South African English",
        locale: "en-ZA",
        lang_prefix: "en",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (en-ZA, LukeNeural)",
        sapi_hint: None,
    },
    // European & World neural voices
    AccentVoice {
        id: "mateo",
        name: "Mateo",
        accent: "Spanish (Spain)",
        locale: "es-ES",
        lang_prefix: "es",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (es-ES, AlvaroNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "diego",
        name: "Diego",
        accent: "Spanish (Mexico)",
        locale: "es-MX",
        lang_prefix: "es",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (es-MX, JorgeNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "lucas",
        name: "Lucas",
        accent: "French (France)",
        locale: "fr-FR",
        lang_prefix: "fr",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (fr-FR, YvesNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "gabriel",
        name: "Gabriel",
        accent: "French (Canada)",
        locale: "fr-CA",
        lang_prefix: "fr",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (fr-CA, AntoineNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "lukas",
        name: "Lukas",
        accent: "German",
        locale: "de-DE",
        lang_prefix: "de",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (de-DE, ChristophNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "emre",
        name: "Emre",
        accent: "Turkish",
        locale: "tr-TR",
        lang_prefix: "tr",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (tr-TR, AhmetNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "marco",
        name: "Marco",
        accent: "Italian",
        locale: "it-IT",
        lang_prefix: "it",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (it-IT, DiegoNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "camila",
        name: "Camila",
        accent: "Portuguese (Brazil)",
        locale: "pt-BR",
        lang_prefix: "pt",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (pt-BR, FranciscaNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "dmitri",
        name: "Dmitri",
        accent: "Russian",
        locale: "ru-RU",
        lang_prefix: "ru",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ru-RU, DmitryNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "ananya",
        name: "Ananya",
        accent: "Hindi (India)",
        locale: "hi-IN",
        lang_prefix: "hi",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (hi-IN, SwaraNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "zain",
        name: "Zain",
        accent: "Urdu (Pakistan)",
        locale: "ur-PK",
        lang_prefix: "ur",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ur-PK, AsadNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "haruto",
        name: "Haruto",
        accent: "Japanese",
        locale: "ja-JP",
        lang_prefix: "ja",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ja-JP, KeitaNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "minho",
        name: "Minho",
        accent: "Korean",
        locale: "ko-KR",
        lang_prefix: "ko",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (ko-KR, InJoonNeural)",
        sapi_hint: None,
    },
    AccentVoice {
        id: "wei",
        name: "Wei",
        accent: "Mandarin Chinese",
        locale: "zh-CN",
        lang_prefix: "zh",
        neural_voice: "Microsoft Server Speech Text to Speech Voice (zh-CN, YunxiNeural)",
        sapi_hint: None,
    },
    // Offline Windows SAPI fallback voices
    AccentVoice {
        id: "david_offline",
        name: "David",
        accent: "US English (Offline)",
        locale: "en-US",
        lang_prefix: "en",
        neural_voice: "",
        sapi_hint: Some("David"),
    },
    AccentVoice {
        id: "zira_offline",
        name: "Zira",
        accent: "US English (Offline)",
        locale: "en-US",
        lang_prefix: "en",
        neural_voice: "",
        sapi_hint: Some("Zira"),
    },
];

pub fn voice_by_id(id: &str) -> &'static AccentVoice {
    ACCENT_VOICES
        .iter()
        .find(|v| v.id == id)
        .unwrap_or(&ACCENT_VOICES[0])
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

#[cfg(windows)]
fn mci_send(cmd: &str) -> Result<(), String> {
    use windows_sys::Win32::Media::Multimedia::mciSendStringW;
    let wide = to_wide(cmd);
    let rc = unsafe { mciSendStringW(wide.as_ptr(), std::ptr::null_mut(), 0, 0) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("Windows audio command failed (code {rc})"))
    }
}

#[cfg(not(windows))]
fn mci_send(_cmd: &str) -> Result<(), String> {
    Err("Native Windows audio is only available on Windows.".to_string())
}

static PLAY_SEQ: AtomicU64 = AtomicU64::new(1);

/// Real Microsoft Neural Multi-Accent TTS + Voice Note playback controller.
pub struct AudioEngine {
    tts_speaking: Arc<AtomicBool>,
    tts_cancel: Arc<AtomicBool>,
    tts_generation: Arc<AtomicU64>,
    vn_playing: Arc<AtomicBool>,
    vn_cancel: Arc<AtomicBool>,
    vn_path: Arc<Mutex<Option<PathBuf>>>,
    last_error: Arc<Mutex<Option<String>>>,
    egui_ctx: egui::Context,
}

impl AudioEngine {
    pub fn new(egui_ctx: egui::Context) -> Self {
        Self {
            tts_speaking: Arc::new(AtomicBool::new(false)),
            tts_cancel: Arc::new(AtomicBool::new(false)),
            tts_generation: Arc::new(AtomicU64::new(0)),
            vn_playing: Arc::new(AtomicBool::new(false)),
            vn_cancel: Arc::new(AtomicBool::new(false)),
            vn_path: Arc::new(Mutex::new(None)),
            last_error: Arc::new(Mutex::new(None)),
            egui_ctx,
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.tts_speaking.load(Ordering::Relaxed)
    }

    pub fn playing_voice_note(&self) -> Option<PathBuf> {
        if self.vn_playing.load(Ordering::Relaxed) {
            self.vn_path.lock().ok().and_then(|g| g.clone())
        } else {
            None
        }
    }

    pub fn take_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|mut g| g.take())
    }

    pub fn stop_tts(&self) {
        self.tts_generation.fetch_add(1, Ordering::SeqCst);
        self.tts_cancel.store(true, Ordering::SeqCst);
        self.tts_speaking.store(false, Ordering::SeqCst);
        let _ = mci_send("stop rustpdf_tts");
        let _ = mci_send("close rustpdf_tts");
        self.egui_ctx.request_repaint();
    }

    pub fn stop_voice_note(&self) {
        self.vn_cancel.store(true, Ordering::SeqCst);
        self.vn_playing.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.vn_path.lock() {
            *g = None;
        }
        let _ = mci_send("stop rustpdf_vn");
        let _ = mci_send("close rustpdf_vn");
        self.egui_ctx.request_repaint();
    }

    pub fn stop_all(&self) {
        self.stop_tts();
        self.stop_voice_note();
    }

    /// Reads text aloud using genuine Microsoft Neural accent voices (Salman, Omar, Rajesh, Oliver, Liam...)
    /// via msedge-tts v2 protocol + WinMM MP3 playback, with offline Windows SAPI fallback.
    pub fn speak(&self, text: &str, voice_id: &str) -> Result<(), String> {
        let clean = text.trim();
        if clean.is_empty() {
            return Err("No readable text to speak.".to_string());
        }
        self.stop_tts();

        let voice = voice_by_id(voice_id);
        let my_gen = self.tts_generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.tts_cancel.store(false, Ordering::SeqCst);
        self.tts_speaking.store(true, Ordering::SeqCst);

        let text_owned = clean.to_string();
        let speaking = Arc::clone(&self.tts_speaking);
        let cancel = Arc::clone(&self.tts_cancel);
        let gen_arc = Arc::clone(&self.tts_generation);
        let err_arc = Arc::clone(&self.last_error);
        let ctx = self.egui_ctx.clone();

        let _ = thread::Builder::new()
            .name("rust-pdf-tts".to_string())
            .spawn(move || {
                let res = if let Some(sapi_name) = voice.sapi_hint {
                    speak_via_windows_sapi(&text_owned, Some(sapi_name), &cancel)
                } else {
                    match speak_via_neural_edge(&text_owned, voice.neural_voice, &cancel, &gen_arc, my_gen) {
                        Ok(()) => Ok(()),
                        Err(err_neural) if !cancel.load(Ordering::Relaxed) => {
                            // Try offline Windows SAPI as fallback if completely offline
                            if speak_via_windows_sapi(&text_owned, None, &cancel).is_ok() {
                                Ok(())
                            } else {
                                Err(err_neural)
                            }
                        }
                        Err(e) => Err(e),
                    }
                };
                if let Err(e) = res {
                    if !cancel.load(Ordering::Relaxed) {
                        if let Ok(mut g) = err_arc.lock() {
                            *g = Some(e);
                        }
                    }
                }
                if gen_arc.load(Ordering::SeqCst) == my_gen {
                    speaking.store(false, Ordering::SeqCst);
                }
                ctx.request_repaint();
            });

        Ok(())
    }

    /// Plays or toggles a recorded `.wav` voice note pinned on a PDF page.
    pub fn toggle_voice_note(&self, path: &Path) -> Result<bool, String> {
        if let Some(cur) = self.playing_voice_note() {
            if cur == path {
                self.stop_voice_note();
                return Ok(false);
            }
        }
        if !path.exists() {
            return Err("Voice note audio file was moved or deleted.".to_string());
        }
        self.stop_voice_note();
        self.vn_cancel.store(false, Ordering::SeqCst);
        self.vn_playing.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.vn_path.lock() {
            *g = Some(path.to_path_buf());
        }

        let p_owned = path.to_path_buf();
        let playing = Arc::clone(&self.vn_playing);
        let cancel = Arc::clone(&self.vn_cancel);
        let path_arc = Arc::clone(&self.vn_path);
        let err_arc = Arc::clone(&self.last_error);
        let ctx = self.egui_ctx.clone();

        let _ = thread::Builder::new()
            .name("rust-pdf-voicenote-play".to_string())
            .spawn(move || {
                let p_str = p_owned.to_string_lossy().replace('"', "");
                let _ = mci_send("close rustpdf_vn");
                if let Err(e) = mci_send(&format!("open \"{p_str}\" type waveaudio alias rustpdf_vn"))
                {
                    if let Ok(mut g) = err_arc.lock() {
                        *g = Some(e);
                    }
                } else {
                    let _ = mci_send("play rustpdf_vn wait");
                    let _ = mci_send("close rustpdf_vn");
                }
                if !cancel.load(Ordering::Relaxed) {
                    playing.store(false, Ordering::SeqCst);
                    if let Ok(mut g) = path_arc.lock() {
                        *g = None;
                    }
                }
                ctx.request_repaint();
            });

        Ok(true)
    }
}

fn escape_ssml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' && c != '\r' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn synthesize_neural_chunk(text: &str, neural_voice: &str) -> Result<Vec<u8>, String> {
    let config = SpeechConfig {
        voice_name: neural_voice.to_string(),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".to_string(),
        pitch: 0,
        rate: 0,
        volume: 0,
    };
    let safe_text = escape_ssml_text(text);
    let mut last_err = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(350 * attempt as u64));
        }
        let mut tts = match client::connect() {
            Ok(c) => c,
            Err(e) => {
                last_err = format!("Neural TTS connect failed: {e}");
                continue;
            }
        };
        match tts.synthesize(&safe_text, &config) {
            Ok(audio) if audio.audio_bytes.len() >= 256 => return Ok(audio.audio_bytes),
            Ok(_) => {
                last_err = "Neural TTS returned empty audio.".to_string();
            }
            Err(e) => {
                last_err = format!("Neural TTS synthesize failed: {e}");
            }
        }
    }
    Err(last_err)
}

fn speak_via_neural_edge(
    text: &str,
    neural_voice: &str,
    cancel: &Arc<AtomicBool>,
    gen_arc: &Arc<AtomicU64>,
    my_gen: u64,
) -> Result<(), String> {
    let chunks = split_tts_chunks(text, 650);
    let tmp_dir = std::env::temp_dir();
    let config = SpeechConfig {
        voice_name: neural_voice.to_string(),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".to_string(),
        pitch: 0,
        rate: 0,
        volume: 0,
    };
    let mut shared_tts = client::connect().ok();

    for chunk in chunks {
        if cancel.load(Ordering::Relaxed) || gen_arc.load(Ordering::SeqCst) != my_gen {
            break;
        }
        let safe_chunk = escape_ssml_text(&chunk);
        let mp3 = match shared_tts
            .as_mut()
            .and_then(|tts| tts.synthesize(&safe_chunk, &config).ok())
            .filter(|a| a.audio_bytes.len() >= 256)
        {
            Some(audio) => audio.audio_bytes,
            None => {
                shared_tts = None;
                synthesize_neural_chunk(&chunk, neural_voice)?
            }
        };
        if cancel.load(Ordering::Relaxed) || gen_arc.load(Ordering::SeqCst) != my_gen {
            break;
        }

        let seq = PLAY_SEQ.fetch_add(1, Ordering::Relaxed);
        let mp3_file = tmp_dir.join(format!("rustpdf_tts_{seq}.mp3"));
        std::fs::write(&mp3_file, &mp3)
            .map_err(|e| format!("Failed writing audio buffer: {e}"))?;

        let p_str = mp3_file.to_string_lossy().replace('"', "");
        let _ = mci_send("close rustpdf_tts");
        mci_send(&format!("open \"{p_str}\" type mpegvideo alias rustpdf_tts"))?;
        let _ = mci_send("play rustpdf_tts wait");
        let _ = mci_send("close rustpdf_tts");
        let _ = std::fs::remove_file(&mp3_file);
    }

    Ok(())
}

fn speak_via_windows_sapi(
    text: &str,
    voice_hint: Option<&str>,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let seq = PLAY_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_txt = std::env::temp_dir().join(format!("rust_pdf_sapi_{seq}.txt"));
        std::fs::write(&tmp_txt, text).map_err(|e| format!("Failed preparing speech text: {e}"))?;
        let escaped = tmp_txt.to_string_lossy().replace('\'', "''");
        let select_cmd = match voice_hint {
            Some(hint) => format!(
                "$v = $s.GetInstalledVoices() | Where-Object {{ $_.VoiceInfo.Name -like '*{hint}*' }} | Select-Object -First 1; if ($v) {{ $s.SelectVoice($v.VoiceInfo.Name) }};"
            ),
            None => String::new(),
        };
        let script = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; {select_cmd} $t = Get-Content -Raw -Encoding UTF8 '{escaped}'; $s.Speak($t); $s.Dispose()"
        );
        let mut child = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed starting offline SAPI voice: {e}"))?;

        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => thread::sleep(Duration::from_millis(60)),
                Err(_) => break,
            }
        }
        let _ = std::fs::remove_file(&tmp_txt);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (text, voice_hint, cancel);
        Err("Offline SAPI speech is only available on Windows.".to_string())
    }
}

fn split_tts_chunks(text: &str, max_chars: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let wlen = word.chars().count();
        if !cur.is_empty() && cur.chars().count() + 1 + wlen > max_chars {
            chunks.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
        let ends_sent = word.ends_with('.')
            || word.ends_with('?')
            || word.ends_with('؟')
            || word.ends_with('!')
            || word.ends_with('،')
            || word.ends_with(';');
        if ends_sent && cur.chars().count() >= max_chars / 2 {
            chunks.push(std::mem::take(&mut cur));
        }
    }
    if !cur.trim().is_empty() {
        chunks.push(cur);
    }
    chunks
}

// =========================================================================
// Native Windows Microphone Voice Note Recorder (winmm.dll MCI waveaudio)
// =========================================================================

pub struct VoiceRecorder {
    recording: bool,
    started_at: Option<Instant>,
}

impl Default for VoiceRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceRecorder {
    pub fn new() -> Self {
        Self {
            recording: false,
            started_at: None,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn elapsed_secs(&self) -> f32 {
        self.started_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0)
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.cancel();
        let _ = mci_send("close rustpdf_rec");
        mci_send("open new type waveaudio alias rustpdf_rec")?;
        let _ = mci_send("set rustpdf_rec bitspersample 16 channels 1 samplespersec 22050");
        mci_send("record rustpdf_rec")?;
        self.recording = true;
        self.started_at = Some(Instant::now());
        Ok(())
    }

    pub fn stop_and_save(&mut self) -> Result<(PathBuf, f32), String> {
        if !self.recording {
            return Err("Not currently recording.".to_string());
        }
        let dur = self.elapsed_secs().max(0.5);
        self.recording = false;
        self.started_at = None;

        let dir = voice_notes_dir()?;
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed creating voice notes folder: {e}"))?;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let dest = dir.join(format!("vn_{ts}.wav"));
        let dest_str = dest.to_string_lossy().replace('"', "");

        let _ = mci_send("stop rustpdf_rec");
        let save_res = mci_send(&format!("save rustpdf_rec \"{dest_str}\""));
        let _ = mci_send("close rustpdf_rec");
        save_res?;

        Ok((dest, dur))
    }

    pub fn cancel(&mut self) {
        if self.recording {
            let _ = mci_send("stop rustpdf_rec");
            let _ = mci_send("close rustpdf_rec");
            self.recording = false;
            self.started_at = None;
        }
    }
}

fn voice_notes_dir() -> Result<PathBuf, String> {
    directories::ProjectDirs::from("app", "RustPDF", "Rust PDF")
        .map(|d| d.data_local_dir().join("voice_notes"))
        .ok_or_else(|| "Could not locate app data directory for voice notes.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_voices_have_unique_ids_and_neural_models() {
        let mut ids = std::collections::HashSet::new();
        let mut models = std::collections::HashSet::new();
        for v in ACCENT_VOICES {
            assert!(ids.insert(v.id), "Duplicate voice id: {}", v.id);
            if !v.neural_voice.is_empty() {
                assert!(
                    models.insert(v.neural_voice),
                    "Duplicate neural voice model: {}",
                    v.neural_voice
                );
            }
        }
        assert!(models.len() >= 30, "Expected at least 30 unique neural voice actors");
        assert_eq!(escape_ssml_text("A & B < C > \"D\""), "A &amp; B &lt; C &gt; &quot;D&quot;");
    }

    #[test]
    #[ignore = "live network check against Microsoft Neural TTS"]
    fn live_neural_voices_are_distinct() {
        let salman = synthesize_neural_chunk("مرحبا أنا سلمان", voice_by_id("salman").neural_voice)
            .expect("Salman Saudi Neural TTS failed");
        let rajesh = synthesize_neural_chunk("Hello I am Rajesh", voice_by_id("rajesh").neural_voice)
            .expect("Rajesh Indian Neural TTS failed");
        let oliver = synthesize_neural_chunk("Hello I am Oliver", voice_by_id("oliver").neural_voice)
            .expect("Oliver British Neural TTS failed");
        assert!(salman.len() > 2000);
        assert!(rajesh.len() > 2000);
        assert!(oliver.len() > 2000);
        assert_ne!(rajesh, oliver);
    }
}
