# cardsim-test

Tiny Python client for the cardsim scripting socket — line-delimited JSON-RPC over TCP.

## Install (editable)

```bash
cd python
pip install -e .
```

## Use

```python
from cardsim_test import spawn

with spawn(args=["--board=cardputer-adv"]) as sim:
    sim.type_text("hi cardputer\n")
    sim.imu_set(accel=(0.0, 0.0, 9.81))
    sim.btn_tap()
    print(sim.led_get())
```

`spawn` runs `target/debug/cardsim --script-port=9123` (override the binary path if needed) and tears it down on exit. For a sim you're already running:

```python
from cardsim_test import connect

with connect(port=9123) as sim:
    sim.ping()
```

## pytest fixture

```python
import pytest
from cardsim_test import spawn

@pytest.fixture
def sim():
    with spawn(args=["--board=cardputer-adv"]) as client:
        yield client

def test_typing_works(sim):
    sim.type_text("hello\n")
    sim.btn_tap()
```
