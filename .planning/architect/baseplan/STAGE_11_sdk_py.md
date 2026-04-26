# STAGE 11 — `helios-sdk-py` Python SDK via PyO3

**Paste into Claude Code after Stage 10 is green. This is the alpha-complete stage.**

---

You are the **Principal Rust Engineer** continuing Helios. Stage 10 shipped the TUI. The final stage of the 12-stage plan ships the Python SDK — which is how most users will consume Helios.

## What exists

- Complete agent harness: model, memory, tools, hooks, policy, sandbox, engine, CLI, TUI.
- `helios-engine::run()` is the entry point.

Read `helios-blueprint.md` §16 (SDKs) before planning.

## Your mission for this stage

Build `helios-sdk-py`:

1. **`HeliosClient`** — async Python class wrapping the Rust engine.
2. **`@tool` decorator** — register a Python function as a tool.
3. **`@hook` decorator** — register a Python function as a PreToolUse/PostToolUse handler.
4. **Event stream** — Python async iteration over `AgentEvent`s.
5. **Wheel building** via `maturin`.

The alpha ships when this stage is green and `pip install helios-sdk` works.

## Why PyO3 (not CFFI, not subprocess)?

- **Zero-copy strings/bytes** — PyO3's `&str` / `&[u8]` view into Python objects avoids marshalling cost.
- **GIL-aware async** — `pyo3-asyncio` (or newer `pyo3-async-runtimes`) bridges Tokio to asyncio cleanly.
- **Native exception translation** — Rust `Result::Err` becomes a Python exception with a stack trace.
- **Type stubs generation** — via `pyo3-stub-gen`, we get `.pyi` files for IDE autocomplete.

## Explicit scope

### `crates/helios-sdk-py/Cargo.toml`

```toml
[package]
name = "helios-sdk-py"
version.workspace = true
edition.workspace = true

[lib]
name = "helios"
crate-type = ["cdylib"]

[dependencies]
pyo3 = { workspace = true }
pyo3-async-runtimes = { version = "0.23", features = ["tokio-runtime"] }
# All the helios-* crates needed
helios-core = { path = "../helios-core" }
helios-engine = { path = "../helios-engine" }
helios-model = { path = "../helios-model" }
helios-memory = { path = "../helios-memory" }
helios-tools = { path = "../helios-tools" }
helios-hooks = { path = "../helios-hooks" }
helios-policy = { path = "../helios-policy" }
helios-sandbox = { path = "../helios-sandbox" }
tokio = { workspace = true }
serde_json = { workspace = true }
```

### `crates/helios-sdk-py/pyproject.toml`

```toml
[build-system]
requires = ["maturin>=1.7,<2"]
build-backend = "maturin"

[project]
name = "helios-sdk"
version = "0.1.0"
requires-python = ">=3.9"
description = "Claude-Code-class agent harness"
license = { text = "Apache-2.0" }
dependencies = []

[tool.maturin]
module-name = "helios._core"
features = ["pyo3/extension-module"]
python-source = "python"
```

### `crates/helios-sdk-py/src/lib.rs`

```rust
use pyo3::prelude::*;

mod client;
mod tool_registration;
mod hook_registration;
mod events;
mod errors;

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<client::PyHeliosClient>()?;
    m.add_class::<tool_registration::PyToolHandle>()?;
    m.add_class::<hook_registration::PyHookHandle>()?;
    m.add_class::<events::PyAgentEvent>()?;
    m.add_function(wrap_pyfunction!(errors::helios_exception_type, m)?)?;
    Ok(())
}
```

### `crates/helios-sdk-py/src/client.rs`

```rust
#[pyclass(name = "HeliosClient")]
pub struct PyHeliosClient {
    model: String,
    permission_mode: String,
    custom_tools: Vec<Py<tool_registration::PyToolHandle>>,
    custom_hooks: Vec<Py<hook_registration::PyHookHandle>>,
    cancel: CancellationToken,
}

#[pymethods]
impl PyHeliosClient {
    #[new]
    #[pyo3(signature = (model = "claude-sonnet-4-5", permission_mode = "default", ...))]
    fn new(model: &str, permission_mode: &str, ...) -> PyResult<Self> { /* ... */ }

    fn run<'py>(&self, py: Python<'py>, prompt: String) -> PyResult<Bound<'py, PyAny>> {
        let client = self.clone();
        pyo3_async_runtimes::tokio::future_into_py(py, async move {
            // Build AgentContext, call helios_engine::run(), yield events via async generator
        })
    }

    fn close(&self) -> PyResult<()> {
        self.cancel.cancel();
        Ok(())
    }
}
```

### `crates/helios-sdk-py/src/tool_registration.rs`

The `@tool` decorator path:

```rust
#[pyclass(name = "ToolHandle")]
pub struct PyToolHandle {
    name: String,
    description: String,
    schema: serde_json::Value,
    py_callable: Py<PyAny>,
    read_only: bool,
}

struct PyTool {
    handle: Arc<PyToolHandle>,
}

#[async_trait]
impl Tool for PyTool {
    fn name(&self) -> &str { &self.handle.name }
    fn description(&self) -> &str { &self.handle.description }
    fn schema(&self) -> &ToolSchema { &self.handle.schema_compiled }
    fn read_only(&self) -> bool { self.handle.read_only }
    fn source(&self) -> ToolSource { ToolSource::Sdk }

    async fn run(&self, input: serde_json::Value, _ctx: ToolCtx<'_>) -> BoxStream<'static, ToolEvent> {
        let handle = self.handle.clone();
        let output = Python::with_gil(|py| -> PyResult<String> {
            let kwargs = json_to_pykwargs(py, &input)?;
            let result = handle.py_callable.call(py, (), Some(&kwargs))?;
            let s: String = result.extract(py)?;
            Ok(s)
        });
        match output {
            Ok(text) => futures::stream::once(async move {
                ToolEvent::Ok {
                    content: vec![ContentBlock::text(text)],
                    metadata: Default::default(),
                }
            }).boxed(),
            Err(e) => futures::stream::once(async move {
                ToolEvent::Err { message: e.to_string() }
            }).boxed(),
        }
    }
}
```

The Python side:

```python
# python/helios/__init__.py
from helios._core import HeliosClient as _RustClient
from .decorators import tool, hook
from .types import AgentEvent, ToolCall, ToolResult

__all__ = ["HeliosClient", "tool", "hook", "AgentEvent", "ToolCall", "ToolResult"]

class HeliosClient:
    def __init__(self, model="claude-sonnet-4-5", permission_mode="default", tools=None, hooks=None):
        self._rust = _RustClient(model=model, permission_mode=permission_mode)
        for t in (tools or []):
            self._rust.register_tool(t._handle)
        for h in (hooks or []):
            self._rust.register_hook(h._handle)

    async def run(self, prompt):
        async for event in self._rust.run(prompt):
            yield event

    async def __aenter__(self): return self
    async def __aexit__(self, *exc): self._rust.close()
```

```python
# python/helios/decorators.py
from helios._core import ToolHandle, HookHandle
import inspect, json
from typing import Callable, get_type_hints

def tool(*, name: str = None, description: str = None):
    def decorator(fn: Callable):
        schema = _infer_schema_from_type_hints(fn)
        handle = ToolHandle(
            name=name or fn.__name__,
            description=description or (fn.__doc__ or ""),
            schema_json=json.dumps(schema),
            callable=fn,
            read_only=False,  # conservative default
        )
        fn._handle = handle
        return fn
    return decorator

def hook(event: str, *, match: str = None):
    def decorator(fn: Callable):
        handle = HookHandle(event=event, match=match or "", callable=fn)
        fn._handle = handle
        return fn
    return decorator
```

### `crates/helios-sdk-py/src/events.rs`

Python-visible `AgentEvent` objects. Use `#[pyclass]` with `__match_args__` so Python pattern matching works:

```python
async for ev in client.run("..."):
    match ev:
        case AgentEvent.TextDelta(text):
            print(text, end="", flush=True)
        case AgentEvent.ToolUse(name, input):
            print(f"\n🔧 {name}({input})")
        case AgentEvent.ToolResult(content):
            print(f"✓ {content}")
        case AgentEvent.Done(usage, cost_usd):
            print(f"\nDone. Cost: ${cost_usd:.4f}")
```

### `python/helios/py.typed`
Empty marker file — tells mypy the package has type stubs.

### `python/helios/_core.pyi`
Type stubs for everything in the Rust extension — generate via `pyo3-stub-gen` as part of the build.

## Hard constraints

- **GIL discipline** — Never hold the GIL across an `.await`. Use `Python::with_gil` tightly. Extract all needed data out of Python objects, drop the GIL guard, then `.await`.
- **Async bridge** — `pyo3-async-runtimes` converts Rust futures to Python coroutines. Tokio runtime is shared between calls.
- **Cancellation** — Python's `asyncio.CancelledError` propagates to Rust's `CancellationToken` via `pyo3-async-runtimes`.
- **Exception translation** — `HeliosError` variants map to Python exception classes (`HeliosError`, `PermissionDenied`, `StreamTimeout`, `ModelError`).
- **No runtime panics reach Python** — always return `PyResult` or catch panics with `std::panic::catch_unwind`.
- **`abi3-py39`** — single wheel works for Python 3.9–3.13.

## Out of scope

- TypeScript SDK — Stage 14.
- Full MCP client exposure from Python — Stage 12 integration.
- Control plane API — separate workstream.
- Remote Helios (client-server mode) — defer.
- Async context managers for sub-components — defer.

## Process

1. **ExitPlanMode** with binding design and test plan.
2. Build Python-visible event types first. Verify round-trip across the FFI boundary.
3. Build `HeliosClient.run()` with `MockModel` — happy path only.
4. Add `@tool` decorator — verify a Python tool is registered and called from Rust.
5. Add `@hook` decorator — verify PreToolUse fires and modifies input.
6. Integration test: full Python script that runs an agent against `MockModel`, registers a custom tool, receives events.
7. Build wheel with `maturin build --release --strip`.

## Acceptance criteria

```bash
cargo fmt --check
cargo clippy -p helios-sdk-py -- -D warnings
cargo test -p helios-sdk-py --all-features

cd crates/helios-sdk-py
maturin build --release --strip
pip install target/wheels/helios_sdk-0.1.0-*.whl

python -c "
import asyncio
from helios import HeliosClient, tool

@tool(description='Get weather for a city')
async def weather(city: str) -> str:
    return f'Sunny in {city}'

async def main():
    async with HeliosClient(model='mock:canned-weather') as h:
        async for ev in h.run('What\\'s the weather in Tokyo?'):
            print(ev)

asyncio.run(main())
"
```

Plus:

- ≥10 Rust unit tests.
- ≥5 Python integration tests in `python/tests/` run with pytest.
- Type stubs pass `mypy --strict` on an example script.
- Wheel builds on Linux (manylinux) and macOS (arm64 + x86_64) in CI.

## Handoff to alpha

This is the end of the 12-stage build. Ship the alpha:

1. Publish `helios-*` Rust crates to crates.io.
2. Publish the Python wheel to PyPI as `helios-sdk`.
3. Tag the release (`v0.1.0-alpha.1`) and write a release post.
4. Post to HN, Rust subreddit, r/LocalLLaMA, Anthropic Discord.

Then move to Stage 12+ (MCP integration, real Lunaris, TypeScript SDK, control plane) based on alpha feedback.

---

**Begin with ExitPlanMode.**
