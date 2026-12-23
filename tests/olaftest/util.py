"""Small helpers."""
import time


def wait_for(pred, timeout: float = 5, step: float = 0.2):
    end = time.time() + timeout
    while time.time() < end:
        v = pred()
        if v:
            return v
        time.sleep(step)
    return pred()
