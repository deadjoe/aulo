"""Exercise the production bridge wire format without importing model packages."""
import io
import sys
from unittest.mock import Mock, patch

from test_bridge import WORK_ID, bridge

errors = [
    "leaves no room for a song", "CUDA out of memory", "cudaErrorInsufficientDriver",
    "model.gguf' is truncated or corrupt", "no prebuilt yue2.cpp", "non-ASCII characters", "unexpected",
]
assert {reason for reason, _ in bridge.FAILURE_PATTERNS} <= {
    bridge.failure_reason(RuntimeError(error)) for error in errors
}
commands = bridge.Commands(io.BytesIO())
for _ in errors:
    commands.queue.put(("generate", {"workId": WORK_ID}))
commands.queue.put(("shutdown", None))
engine = Mock()
engine.generate.side_effect = [RuntimeError(error) for error in errors]
with patch.object(bridge, "Engine", return_value=engine), patch.object(bridge.traceback, "print_exc"):
    bridge.serve({"backend": "torch"}, commands,
                 lambda event, **fields: bridge.emit(sys.stdout, event, **fields))
