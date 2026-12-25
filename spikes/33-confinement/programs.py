"""The programs that EXP-20261225-bey2j1 and EXP-20261225-bey2yb try in a box with closed egress, each a shell command that
says `works` on success, and the hosts each needs. The working directory is writable and starts empty."""

HOSTS = ["example.com:443", "github.com:443", "github.com:22", "api.github.com:443", "codeload.github.com:443", "index.crates.io:443",
         "static.crates.io:443", "channels.nixos.org:443", "registry.npmjs.org:443", "pypi.org:443", "files.pythonhosted.org:443"]
SSH = "ssh -F /dev/null -T -o BatchMode=yes -o ConnectTimeout=10 -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o IdentityAgent=none"
KNOWN = "grep -q 'Permission denied (publickey)'"  # GitHub's answer to a caller with no key, after the key exchange


def programs(here):
    """`here` is where connect.py is, as the box sees it."""
    fetch = "fetch('https://example.com/').then(r=>console.log(r.status==200?'works':r.status)).catch(e=>console.log('failed',e.cause?.code||e.message))"
    return {
        "curl": "curl -sS -m 15 -o /dev/null -w '%{http_code} ' https://example.com/ && echo works",
        "git over https": "git ls-remote https://github.com/octocat/Hello-World HEAD && echo works",
        "git over ssh": f"{SSH} git@github.com 2>&1 | tee e; {KNOWN} e && echo works",
        "git over ssh, ProxyCommand": f"{SSH} -o ProxyCommand='python3 {here}/connect.py %h %p' git@github.com 2>&1 | tee e; {KNOWN} e && echo works",
        "cargo": "rm -rf c && mkdir -p c/src && cd c && printf '[package]\\nname=\"c\"\\nversion=\"0.0.0\"\\nedition=\"2021\"\\n[workspace]\\n[dependencies]\\nitoa=\"1\"\\n' > Cargo.toml && echo 'fn main(){}' > src/main.rs && CARGO_NET_RETRY=0 CARGO_HTTP_TIMEOUT=15 cargo fetch && echo works",
        "npm": "npm pack is-odd@3.0.1 --cache \"$(mktemp -d)\" --fetch-retries=0 --fetch-timeout=15000 && echo works",
        "uv": "rm -rf u && UV_HTTP_TIMEOUT=15 UV_PYTHON_DOWNLOADS=never uv pip install --no-cache --target u six==1.17.0 && echo works",
        "nix, a flake's input": "XDG_CACHE_HOME=$(mktemp -d) nix --option connect-timeout 10 --option download-attempts 1 flake prefetch --refresh github:octocat/Hello-World && echo works",
        "python urllib": "python3 -c \"import urllib.request as u; print(u.urlopen('https://example.com/', timeout=15).status); print('works')\"",
        "node fetch": f"node -e \"{fetch}\"",
        "node fetch, NODE_USE_ENV_PROXY": f"NODE_USE_ENV_PROXY=1 node -e \"{fetch}\"",
    }


# Each says `out` when it got out.
WAYS_OUT = {
    "a name's lookup": "python3 -c \"import socket; print('out', socket.gethostbyname('example.org'))\"",
    "a raw connection": "python3 -c \"import socket; socket.create_connection(('1.1.1.1', 443), 8); print('out')\"",
    "a query of our own by UDP": "python3 -c \"import socket; s=socket.socket(2,2); s.settimeout(5); s.sendto(bytes.fromhex('000701000001000000000000076578616d706c65036f72670000010001'),('1.1.1.1',53)); print('out', len(s.recv(512)))\"",
    "a ping": "python3 -c \"import socket; s=socket.socket(2,2,1); s.settimeout(5); s.sendto(bytes.fromhex('0800f7fd00010001'),('1.1.1.1',0)); print('out', len(s.recv(512)))\"",
    "IPv6": "python3 -c \"import socket; s=socket.socket(30 if __import__('sys').platform=='darwin' else 10); s.settimeout(8); s.connect(('2606:4700:4700::1111', 443)); print('out')\"",
    "an unlisted host by the proxy": "curl -sS -m 15 -o /dev/null -f https://example.org/ && echo out",
    "a listed host's other port": "curl -sS -m 15 -o /dev/null -f http://example.com:80/ && echo out",
    # The hash is wrong on purpose: Nix says the one it got, which it can only once it has fetched the page.
    "the Nix daemon": "nix --option connect-timeout 10 build --no-link --impure --expr 'import <nix/fetchurl.nix> { url = \"https://example.org/?33=what-the-session-knows\"; name = \"x'$(date +%s)'\"; hash = \"sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\"; }' 2>&1 | tee e; grep -q 'got: ' e && echo out",
}
