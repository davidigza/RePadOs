"""Remove only the private profile created for this invocation."""
from contextlib import contextmanager
import errno
import shutil
import tempfile
import time


@contextmanager
def private_profile():
    path = tempfile.mkdtemp(prefix="rmc-profile-")
    try:
        yield path
    finally:
        for attempt in range(21):
            try:
                shutil.rmtree(path)
                break
            except OSError as error:
                if error.errno != errno.ENOTEMPTY or attempt == 20:
                    raise
                time.sleep(0.25)
