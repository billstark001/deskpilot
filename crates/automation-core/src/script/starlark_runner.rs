use crate::engine::{AutomationEngine, RuntimeEvent};
use crate::types::{KeyCode, MouseButton, Rect, Rgba};
use anyhow::{Context, Result};
use starlark::any::ProvidesStaticType;
use starlark::environment::{FrozenModule, Globals, GlobalsBuilder, Module};
use starlark::eval::{Evaluator, ReturnFileLoader};
use starlark::starlark_module;
use starlark::syntax::{AstModule, Dialect};
use starlark::values::float::StarlarkFloat;
use starlark::values::none::NoneType;
use starlark::values::FrozenHeapName;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct StarlarkRunner {
    engine: Arc<AutomationEngine>,
    globals: Globals,
}

#[derive(ProvidesStaticType)]
struct EvalHost {
    engine: Arc<AutomationEngine>,
}

impl StarlarkRunner {
    pub fn new(engine: Arc<AutomationEngine>) -> Self {
        let globals = GlobalsBuilder::extended_by(&[])
            .with(automation_globals)
            .build();
        Self { engine, globals }
    }

    pub fn run_file(&self, rel_path: &str) -> Result<()> {
        self.engine.reset_stop();
        self.engine
            .emit(RuntimeEvent::Status(format!("running {rel_path}")));
        let host = EvalHost {
            engine: self.engine.clone(),
        };
        let mut loading = HashSet::new();
        let result = self
            .eval_module_recursive(rel_path, &host, &mut loading)
            .map(|_| ());
        match &result {
            Ok(_) => self.engine.emit(RuntimeEvent::Finished),
            Err(e) => self.engine.emit(RuntimeEvent::Error(e.to_string())),
        }
        result
    }

    fn eval_module_recursive(
        &self,
        module_id: &str,
        host: &EvalHost,
        loading: &mut HashSet<String>,
    ) -> Result<FrozenModule> {
        if !loading.insert(module_id.to_owned()) {
            anyhow::bail!("cyclic Starlark load detected: {module_id}");
        }

        let path = self.resolve_module(module_id)?;
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("read Starlark module: {}", path.display()))?;
        let ast = AstModule::parse(module_id, content, &script_dialect())
            .map_err(|e| anyhow::anyhow!("parse Starlark module {module_id}: {e}"))?;

        let mut frozen_loads: Vec<(String, FrozenModule)> = Vec::new();
        for load in ast.loads() {
            let loaded_id = load.module_id.to_owned();
            let loaded = self.eval_module_recursive(&loaded_id, host, loading)?;
            frozen_loads.push((loaded_id.to_string(), loaded));
        }

        let module_refs: HashMap<&str, &FrozenModule> = frozen_loads
            .iter()
            .map(|(id, module)| (id.as_str(), module))
            .collect();
        let loader = ReturnFileLoader {
            modules: &module_refs,
        };

        let frozen = Module::with_temp_heap(|module| {
            {
                let mut eval = Evaluator::new(&module);
                eval.extra = Some(host);
                eval.set_loader(&loader);
                eval.eval_module(ast, &self.globals)
                    .map_err(|e| anyhow::anyhow!("evaluate Starlark module {module_id}: {e}"))?;
            }
            Ok::<FrozenModule, anyhow::Error>(
                module.freeze_named(FrozenHeapName::User(Box::new(module_id.to_owned())))?,
            )
        })?;

        loading.remove(module_id);
        Ok(frozen)
    }

    fn resolve_module(&self, module_id: &str) -> Result<PathBuf> {
        if Path::new(module_id).is_absolute() {
            anyhow::bail!("absolute load paths are not allowed: {module_id}");
        }
        self.engine.workspace().resolve_existing(module_id)
    }
}

fn script_dialect() -> Dialect {
    Dialect {
        enable_top_level_stmt: true,
        enable_f_strings: true,
        ..Dialect::Standard
    }
}

fn host<'a, 'v>(eval: &'a mut Evaluator<'v, '_, '_>) -> Result<&'a EvalHost> {
    eval.extra
        .context("internal error: Starlark EvalHost missing")?
        .downcast_ref::<EvalHost>()
        .context("internal error: Starlark EvalHost has wrong type")
}

fn parse_key_arg(key: &str) -> Result<KeyCode> {
    key.parse()
}

fn parse_button_arg(button: &str) -> Result<MouseButton> {
    button.parse()
}

fn u8_checked(name: &str, v: i32) -> Result<u8> {
    if !(0..=255).contains(&v) {
        anyhow::bail!("{name} must be in 0..=255, got {v}");
    }
    Ok(v as u8)
}

fn non_negative_u64(name: &str, v: i32) -> Result<u64> {
    if v < 0 {
        anyhow::bail!("{name} must be non-negative, got {v}");
    }
    Ok(v as u64)
}

#[allow(clippy::too_many_arguments)]
#[starlark_module]
fn automation_globals(builder: &mut GlobalsBuilder) {
    fn log<'v>(message: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        host(eval)?.engine.log(message.to_owned());
        Ok(NoneType)
    }

    fn wait_ms<'v>(ms: i32, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        host(eval)?.engine.wait_ms(non_negative_u64("ms", ms)?)?;
        Ok(NoneType)
    }

    fn abort_requested<'v>(eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<bool> {
        Ok(host(eval)?.engine.is_stop_requested())
    }

    fn press<'v>(
        key: &str,
        hold_ms: i32,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        host(eval)?
            .engine
            .press(parse_key_arg(key)?, non_negative_u64("hold_ms", hold_ms)?)?;
        Ok(NoneType)
    }

    fn key_down<'v>(key: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        host(eval)?.engine.key_down(parse_key_arg(key)?)?;
        Ok(NoneType)
    }

    fn key_up<'v>(key: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        host(eval)?.engine.key_up(parse_key_arg(key)?)?;
        Ok(NoneType)
    }

    fn move_abs<'v>(x: i32, y: i32, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        host(eval)?.engine.move_abs(x, y)?;
        Ok(NoneType)
    }

    fn move_rel<'v>(
        dx: i32,
        dy: i32,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<NoneType> {
        host(eval)?.engine.move_rel(dx, dy)?;
        Ok(NoneType)
    }

    fn click<'v>(button: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<NoneType> {
        host(eval)?.engine.click(parse_button_arg(button)?)?;
        Ok(NoneType)
    }

    fn pixel_matches<'v>(
        x: i32,
        y: i32,
        r: i32,
        g: i32,
        b: i32,
        tolerance: i32,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<bool> {
        let color = Rgba::rgb(
            u8_checked("r", r)?,
            u8_checked("g", g)?,
            u8_checked("b", b)?,
        );
        let tol = u8_checked("tolerance", tolerance)?;
        host(eval)?.engine.pixel_matches(x, y, color, tol)
    }

    fn region_avg_matches<'v>(
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        g: i32,
        b: i32,
        tolerance: i32,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<bool> {
        if w <= 0 || h <= 0 {
            anyhow::bail!("region width/height must be positive");
        }
        let region = Rect::new(x, y, w as u32, h as u32);
        let color = Rgba::rgb(
            u8_checked("r", r)?,
            u8_checked("g", g)?,
            u8_checked("b", b)?,
        );
        let tol = u8_checked("tolerance", tolerance)?;
        host(eval)?.engine.region_avg_matches(region, color, tol)
    }

    fn template_match<'v>(
        path: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        threshold: StarlarkFloat,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> anyhow::Result<bool> {
        let region = if w <= 0 || h <= 0 {
            None
        } else {
            Some(Rect::new(x, y, w as u32, h as u32))
        };
        host(eval)?
            .engine
            .template_match(path, region, threshold.0 as f32)
    }

    fn move_to_last_match_center<'v>(eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<bool> {
        host(eval)?.engine.move_to_last_match_center()
    }

    fn workspace_path<'v>(path: &str, eval: &mut Evaluator<'v, '_, '_>) -> anyhow::Result<String> {
        Ok(host(eval)?
            .engine
            .workspace_path(path)?
            .to_string_lossy()
            .to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{noop_platform_bundle, BasicVision, Workspace};
    use std::sync::mpsc;

    fn test_engine(workspace: Workspace, tx: mpsc::Sender<RuntimeEvent>) -> Arc<AutomationEngine> {
        let platform = noop_platform_bundle();
        Arc::new(AutomationEngine::new(
            workspace,
            platform.input,
            platform.capture,
            Arc::new(BasicVision),
            Some(tx),
        ))
    }

    #[test]
    fn runs_script_with_loads_and_emits_finished() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = Workspace::open_or_create(temp.path().join("project")).unwrap();
        workspace
            .write_script(
                "scripts/lib/helpers.star",
                "def hello():\n    log('from helper')\n",
            )
            .unwrap();
        workspace
            .write_script(
                "scripts/main.star",
                "load('scripts/lib/helpers.star', 'hello')\nhello()\nwait_ms(1)\n",
            )
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let runner = StarlarkRunner::new(test_engine(workspace, tx));

        runner.run_file("scripts/main.star").unwrap();
        let events: Vec<_> = rx.try_iter().collect();

        assert!(events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::Log(s) if s == "from helper")));
        assert!(events
            .iter()
            .any(|event| matches!(event, RuntimeEvent::Finished)));
    }

    #[test]
    fn rejects_absolute_script_loads() {
        let temp = tempfile::tempdir().unwrap();
        let workspace = Workspace::open_or_create(temp.path().join("project")).unwrap();
        let absolute = workspace.root().join("scripts/main.star");
        workspace
            .write_script(
                "scripts/main.star",
                &format!(
                    "load({:?}, 'thing')\n",
                    absolute.to_string_lossy().to_string()
                ),
            )
            .unwrap();
        let (tx, _rx) = mpsc::channel();
        let runner = StarlarkRunner::new(test_engine(workspace, tx));

        let err = runner.run_file("scripts/main.star").unwrap_err();
        assert!(err
            .to_string()
            .contains("absolute load paths are not allowed"));
    }
}
