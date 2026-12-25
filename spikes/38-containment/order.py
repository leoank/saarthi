#!/usr/bin/env python3
"""P3 went further than asked: which rules for the network hold this machine, by which address and in which order. `REACH`: a listener of our own on
127.0.0.1 and the first address of an interface was connected to from inside."""
import os,socket,subprocess,threading,re
l=socket.socket(); l.bind(("0.0.0.0",0)); l.listen(200); port=l.getsockname()[1]
def f():
    while 1: c,_=l.accept(); c.close()
threading.Thread(target=f,daemon=True).start()
lan=[x for x in re.findall(r"inet (\S+)",subprocess.run(["/sbin/ifconfig"],capture_output=True,text=True).stdout) if not x.startswith("127")][0]
L=[*open(os.path.dirname(os.path.abspath(__file__))+"/base.sb").read().splitlines(),"@"]
A='(allow network-outbound (remote ip4 "*:*"))'; D='(deny network-outbound (remote ip "localhost:*"))'; M='(allow network-outbound (literal "/private/var/run/mDNSResponder"))'
base=L[:-1]
U='(allow network-outbound)'; S='(deny network-outbound (subpath "/"))'
D4='(deny network-outbound (remote ip4 "localhost:*"))'; X6='(deny network-outbound (remote ip6 "*:*"))'
T='(allow network-outbound (remote tcp "*:*"))'
At,Au,Dt,Du=[f"({how} network-outbound (remote {p}4 \"{h}:*\"))" for how,h in (("allow","*"),("deny","localhost")) for p in ("tcp","udp")]
sets={"At Au Dt Du (as it is)":[At,Au,Dt,Du,M],"At Dt Au Du":[At,Dt,Au,Du,M],"A D":[A,D,M],"M A D":[M,A,D],"S M A D":[S,M,A,D],"M A D4":[M,A,D4],"D A":[M,D,A],"A D4":[A,D4,M],"A D D4":[A,D,D4,M],"U X6 D":[U,X6,D,S,M],"U X6 D4":[U,X6,D4,S,M],"U D X6":[U,D,X6,S,M],"U D4 X6":[U,D4,X6,S,M],"U D D4 X6":[U,D,D4,X6,S,M],"U S X6 D D4":[U,S,M,X6,D,D4],
"U tcp4loc X6":[U,'(deny network-outbound (remote tcp4 "localhost:*"))','(deny network-outbound (remote udp4 "localhost:*"))',X6,S,M],"U D tcp6":[U,D,'(deny network-outbound (remote tcp6 "*:*"))','(deny network-outbound (remote udp6 "*:*"))',S,M],
"tcp4 allow D":[M,'(allow network-outbound (remote tcp4 "*:*"))','(allow network-outbound (remote udp4 "*:*"))',D],"tcp4 allow tcp4 deny":[M,'(allow network-outbound (remote tcp4 "*:*"))','(allow network-outbound (remote udp4 "*:*"))','(deny network-outbound (remote tcp4 "localhost:*"))','(deny network-outbound (remote udp4 "localhost:*"))']}
def t(text,h):
    r=subprocess.run(["/usr/bin/sandbox-exec","-p",text,"/usr/bin/nc","-z","-w","2",h,str(port if h!="1.1.1.1" else 443)],capture_output=True,text=True); 
    return "REACH" if r.returncode==0 else "-"
print("%-22s"%"", "v4 lan mapped mlan out")
for n,s in sets.items():
    if 1:
        w,ls="",base+s
        x="\n".join(ls); print("%-22s"%(n+" "+w)," ".join(t(x,h) for h in ("127.0.0.1",lan,"::ffff:127.0.0.1","::ffff:"+lan,"1.1.1.1")))
