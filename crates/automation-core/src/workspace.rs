use anyhow::{Context, Result};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    pub fn default_root() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
            .join("rust-auto-workspace")
    }

    pub fn open_or_create(path: impl Into<PathBuf>) -> Result<Self> {
        let root = path.into();
        fs::create_dir_all(root.join("scripts"))?;
        fs::create_dir_all(root.join("assets"))?;
        fs::create_dir_all(root.join("recordings"))?;
        let root = root.canonicalize().context("canonicalize workspace root")?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn resolve_existing(&self, rel_or_abs: impl AsRef<Path>) -> Result<PathBuf> {
        let input = rel_or_abs.as_ref();
        let joined = if input.is_absolute() {
            input.to_path_buf()
        } else {
            self.root.join(input)
        };
        let full = joined.canonicalize().with_context(|| format!("canonicalize {}", joined.display()))?;
        if !full.starts_with(&self.root) {
            anyhow::bail!("path escapes workspace: {}", input.display());
        }
        Ok(full)
    }

    pub fn resolve_for_write(&self, rel_or_abs: impl AsRef<Path>) -> Result<PathBuf> {
        let input = rel_or_abs.as_ref();
        reject_parent_components(input)?;
        let full = if input.is_absolute() {
            input.to_path_buf()
        } else {
            self.root.join(input)
        };
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)?;
            let parent_can = parent.canonicalize()?;
            if !parent_can.starts_with(&self.root) {
                anyhow::bail!("path escapes workspace: {}", input.display());
            }
        }
        Ok(full)
    }

    pub fn read_script(&self, rel: &str) -> Result<String> {
        let path = self.resolve_existing(rel)?;
        Ok(fs::read_to_string(path)?)
    }

    pub fn write_script(&self, rel: &str, content: &str) -> Result<()> {
        let path = self.resolve_for_write(rel)?;
        fs::write(path, content)?;
        Ok(())
    }

    pub fn ensure_example_files(&self) -> Result<()> {
        let main = self.root.join("scripts/main.star");
        if !main.exists() {
            fs::write(&main, DEFAULT_MAIN)?;
        }
        let helpers = self.root.join("scripts/lib/helpers.star");
        if !helpers.exists() {
            fs::create_dir_all(helpers.parent().unwrap())?;
            fs::write(&helpers, DEFAULT_HELPERS)?;
        }
        Ok(())
    }

    pub fn list_scripts(&self) -> Result<Vec<String>> {
        let scripts = self.root.join("scripts");
        let mut out = Vec::new();
        collect_star_files(&self.root, &scripts, &mut out)?;
        out.sort();
        Ok(out)
    }
}

fn reject_parent_components(path: &Path) -> Result<()> {
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            anyhow::bail!("parent path components are not allowed: {}", path.display());
        }
    }
    Ok(())
}

fn collect_star_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_star_files(root, &path, out)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("star") {
            let rel = path.strip_prefix(root)?.to_string_lossy().replace('\\', "/");
            out.push(rel);
        }
    }
    Ok(())
}

const DEFAULT_HELPERS: &str = r#"def tap_key(k):
    press(k, 50)
"#;

const DEFAULT_MAIN: &str = r#"load("scripts/lib/helpers.star", "tap_key")

log("running example script")
tap_key("A")
wait_ms(150)
move_rel(25, 0)
click("left")

# Limited CV examples:
# if pixel_matches(100, 100, 255, 0, 0, 10):
#     log("red-ish pixel found")
#
# if template_match("assets/button.png", 0, 0, 0, 0, 0.92):
#     move_to_last_match_center()
#     click("left")
"#;
