#!/usr/bin/env python3
"""EXP-20261225-n6ffnc, P3: whether any rule keeps a process in a seatbelt box from the environment of the user's others, by
`sysctl kern.procargs2`. Needs a C compiler, as python itself does not start where no sysctl may be read."""
import tempfile
import subprocess,sys,os,time
here=os.path.dirname(os.path.abspath(__file__))
d=os.path.realpath(tempfile.mkdtemp(prefix="f38."))
subprocess.run(["cc",here+"/procargs.c","-o",d+"/a"],check=True)
base=open(here+"/base.sb").read()+'(allow file-read* (subpath "/nix/store") (subpath "%s"))\n'%d
o=subprocess.Popen([sys.executable,"-c","import time;time.sleep(60)"],env={"SECRET33":"x"}); time.sleep(.5)
noread=base.replace("(allow sysctl-read)\n","")
T={"all allowed":base,"deny all":base+"(deny sysctl-read)","never allowed":noread,"kern.":base+'(deny sysctl-read (sysctl-name-prefix "kern."))',"kern.osrelease only":noread+'(allow sysctl-read (sysctl-name "kern.osrelease"))',
"all but by require-not":noread+'(allow sysctl-read (require-not (sysctl-name-prefix "kern.procargs")))',"regex .*":noread+'(allow sysctl-read (sysctl-name-regex #".*"))',"prefix empty":noread+'(allow sysctl-read (sysctl-name-prefix "kern.") (sysctl-name-prefix "hw."))'}
for n,p in T.items():
    r=subprocess.run(["/usr/bin/sandbox-exec","-p",p,d+"/a",str(o.pid)],capture_output=True,text=True); print(n,r.returncode,(r.stdout+r.stderr).strip()[-200:])
o.kill()
