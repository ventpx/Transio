"""Start the isolated reference binary prepared by vapor.py on the replay port."""
import os
from pathlib import Path
import sys

binary = Path(os.environ["EASYDICT_VAPOR_ORACLE"])
home = binary.parents[3] / "env/home"
home.mkdir(parents=True, exist_ok=True)
os.environ["HOME"] = os.environ["CFFIXED_USER_HOME"] = str(home)
os.execv(binary, [str(binary), sys.argv[1]])
