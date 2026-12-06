//! The AppImage install wizard's state (InstallWizard.svelte): the file a
//! drop or `komble <file>` handed over, the name and version to install it
//! as, and the step. One decision per step: Details → Install → Done.

use komble_core::util::slug;
use serde_json::Value;

/// What `appimage_file_info` says about the file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileInfo {
    pub path: String,
    pub name: String,
    pub version: String,
    pub size: u64,
    /// The file goes through `eep add` (it moves into Applications; eep
    /// reads the name and version itself).
    pub eep: bool,
}

impl FileInfo {
    pub fn from_json(v: &Value) -> FileInfo {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        FileInfo {
            path: s("path"),
            name: s("suggestedName"),
            version: s("suggestedVersion"),
            size: v.get("size").and_then(Value::as_u64).unwrap_or(0),
            eep: v.get("eep").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    /// The file's name (`path.split("/").pop()`).
    pub fn file_name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }

    /// The folder it is in.
    pub fn folder(&self) -> &str {
        match self.path.rfind('/') {
            Some(i) => &self.path[..i],
            None => "",
        }
    }
}

/// The wizard's steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    #[default]
    Info,
    Installing,
    Done,
}

impl Step {
    /// 0, 1, 2: the step indicator's current one.
    pub fn index(self) -> usize {
        match self {
            Step::Info => 0,
            Step::Installing => 1,
            Step::Done => 2,
        }
    }
}

/// The step labels.
pub const STEPS: [&str; 3] = ["Details", "Install", "Done"];

/// The open wizard. It exists from the moment a file is handed over; it is
/// drawn once the file's facts are in (`info`), as the page did.
#[derive(Debug, Clone, Default)]
pub struct Wizard {
    /// The file handed over.
    pub file: String,
    pub info: Option<FileInfo>,
    pub name: String,
    pub version: String,
    pub step: Step,
    /// Why the last install failed (on the Details step).
    pub error: String,
    /// The back end said it is adding the app to the menu.
    pub integrating: bool,
}

impl Wizard {
    pub fn new(file: String) -> Wizard {
        Wizard {
            file,
            ..Wizard::default()
        }
    }

    /// The file's facts arrived: the suggested name and version fill the fields.
    pub fn read(&mut self, info: FileInfo) {
        self.name = info.name.clone();
        self.version = info.version.clone();
        self.info = Some(info);
    }

    /// The id the back end reports progress under (`slugify(name)`).
    pub fn id(&self) -> String {
        slug(&self.name)
    }

    /// Whether Install may be pressed: a name (eep reads its own, so there
    /// it is always the suggested one) and the Details step.
    pub fn can_install(&self) -> bool {
        self.info.is_some() && self.step == Step::Info && !self.name.trim().is_empty()
    }

    /// Install was pressed: what to install, as what. `None` when it may not.
    pub fn start(&mut self) -> Option<(String, String, String)> {
        if !self.can_install() {
            return None;
        }
        let info = self.info.as_ref()?;
        let name = match self.name.trim() {
            "" => info.name.clone(),
            n => n.to_string(),
        };
        self.step = Step::Installing;
        self.error.clear();
        self.integrating = false;
        Some((info.path.clone(), name, self.version.trim().to_string()))
    }

    /// The install ended.
    pub fn finished(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => self.step = Step::Done,
            Err(e) => {
                self.error = e;
                self.step = Step::Info;
            }
        }
    }

    /// Esc, Cancel, Done: everything but an install that runs may close it.
    pub fn can_close(&self) -> bool {
        self.step != Step::Installing
    }

    /// The line under "Installing …".
    pub fn phase(&self) -> &'static str {
        if self.info.as_ref().is_some_and(|i| i.eep) {
            "Moving it into Applications…"
        } else if self.integrating {
            "Adding it to your app menu…"
        } else {
            "Copying it into place…"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn info() -> FileInfo {
        FileInfo::from_json(&json!({
            "path": "/home/you/Downloads/Cursor-1.6.27-x86_64.AppImage",
            "suggestedName": "Cursor",
            "suggestedVersion": "1.6.27",
            "size": 214958080,
        }))
    }

    #[test]
    fn the_file_name_and_its_folder() {
        let i = info();
        assert_eq!(i.file_name(), "Cursor-1.6.27-x86_64.AppImage");
        assert_eq!(i.folder(), "/home/you/Downloads");
        assert!(!i.eep);
    }

    #[test]
    fn details_then_install_then_done_and_a_failure_goes_back() {
        let mut w = Wizard::new("/x.AppImage".into());
        assert!(!w.can_install(), "nothing read yet");
        w.read(info());
        assert_eq!((w.name.as_str(), w.version.as_str()), ("Cursor", "1.6.27"));
        w.name = "  ".into();
        assert_eq!(w.start(), None, "no name, no install");
        w.name = " My Cursor ".into();
        let go = w.start().expect("installs");
        assert_eq!(go.1, "My Cursor");
        assert_eq!(w.step, Step::Installing);
        assert!(!w.can_close(), "Esc waits while it installs");
        assert_eq!(w.phase(), "Copying it into place…");
        w.integrating = true;
        assert_eq!(w.phase(), "Adding it to your app menu…");
        w.finished(Err("No space left on device".into()));
        assert_eq!(
            (w.step, w.error.as_str()),
            (Step::Info, "No space left on device")
        );
        w.start();
        w.finished(Ok(()));
        assert_eq!(w.step, Step::Done);
        assert_eq!(w.step.index(), 2);
        assert!(w.can_close());
    }

    #[test]
    fn eep_moves_the_file_itself() {
        let mut w = Wizard::new("/x.AppImage".into());
        let mut i = info();
        i.eep = true;
        w.read(i);
        w.start();
        assert_eq!(w.phase(), "Moving it into Applications…");
        assert_eq!(w.id(), "cursor");
    }
}
