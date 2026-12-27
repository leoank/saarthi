// EXP-20261226-sazn08, H5: who is at the other end of a connection on this machine, by the two ways that macOS has. Its own ends,
// then those of other users that there are now; none is made and none is connected to.
#include <arpa/inet.h>
#include <libproc.h>
#include <pwd.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/proc_info.h>
#include <sys/socket.h>
#include <sys/sysctl.h>
#include <time.h>
#include <unistd.h>

static double ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e3 + t.tv_nsec / 1e6; }

// Is the end `from` -> `to` (ports) one of a program of this user's?
static int mine(int from, int to, int *procs, int *socks) {
    static pid_t pids[8192];
    int n = proc_listpids(PROC_UID_ONLY, getuid(), pids, sizeof pids) / (int)sizeof(pid_t), found = 0;
    *procs = n; *socks = 0;
    for (int i = 0; i < n; i++) {
        int size = proc_pidinfo(pids[i], PROC_PIDLISTFDS, 0, 0, 0);
        if (size <= 0) continue;
        struct proc_fdinfo *fds = malloc(size);
        size = proc_pidinfo(pids[i], PROC_PIDLISTFDS, 0, fds, size);
        for (int k = 0; k < size / (int)sizeof *fds; k++) {
            if (fds[k].proc_fdtype != PROX_FDTYPE_SOCKET) continue;
            struct socket_fdinfo s;
            if (proc_pidfdinfo(pids[i], fds[k].proc_fd, PROC_PIDFDSOCKETINFO, &s, sizeof s) < (int)sizeof s) continue;
            ++*socks;
            if (s.psi.soi_kind != SOCKINFO_TCP) continue;
            struct in_sockinfo *in = &s.psi.soi_proto.pri_tcp.tcpsi_ini;
            if (ntohs(in->insi_lport) == from && ntohs(in->insi_fport) == to) found = 1;
        }
        free(fds);
    }
    return found;
}

// The list that netstat reads: a part has its length and its kind first, and ends on 8.
static int theirs[2];
struct part { unsigned len, kind; };
static int table(int from, int to, int show, int *all) {
    size_t size = 0; sysctlbyname("net.inet.tcp.pcblist_n", 0, &size, 0, 0); size += size / 4;
    char *b = malloc(size); if (sysctlbyname("net.inet.tcp.pcblist_n", b, &size, 0, 0)) { perror("sysctl"); return -2; }
    int lport = 0, fport = 0, found = -1; *all = 0;
    for (size_t at = (*(unsigned *)b + 7) & ~7ul; at + 8 <= size;) {
        struct part *p = (struct part *)(b + at);
        if (p->len < 8 || at + p->len > size) break;
        if (p->kind == 0x10) { fport = ntohs(*(unsigned short *)(b + at + 16)); lport = ntohs(*(unsigned short *)(b + at + 18)); ++*all; }
        if (p->kind == 0x01) {
            unsigned uid = *(unsigned *)(b + at + 64);
            if (lport == from && fport == to) found = uid;
            if (show && uid == 0 && fport) { theirs[0] = lport; theirs[1] = fport; }
            if (show && uid != getuid() && fport) { struct passwd *w = getpwuid(uid); printf("other user's: %d -> %d uid %u %s\n", lport, fport, uid, w ? w->pw_name : "?"); }
        }
        at += (p->len + 7) & ~7u;
    }
    free(b); return found;
}

int main(void) {
    int l = socket(AF_INET, SOCK_STREAM, 0), c = socket(AF_INET, SOCK_STREAM, 0); socklen_t n;
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)}, me;
    bind(l, (void *)&a, sizeof a); listen(l, 4); n = sizeof a; getsockname(l, (void *)&a, &n);
    connect(c, (void *)&a, sizeof a); n = sizeof me; getsockname(c, (void *)&me, &n);
    int s = accept(l, 0, 0), from = ntohs(me.sin_port), to = ntohs(a.sin_port), x, y;
    for (int i = 0; i < 3; i++) { double t = ms(); int f = mine(from, to, &x, &y); printf("proc_pidfdinfo: mine %d in %.1f ms, %d programs, %d sockets\n", f, ms() - t, x, y); }
    for (int i = 0; i < 3; i++) { double t = ms(); int f = table(from, to, 0, &x); printf("pcblist_n: uid %d (I am %d) in %.2f ms, %d in the list\n", f, getuid(), ms() - t, x); }
    table(0, 0, 1, &x);
    // One of root's, that the list names: is it taken for one of mine?
    if (theirs[0]) printf("root's %d -> %d: proc_pidfdinfo says mine %d\n", theirs[0], theirs[1], mine(theirs[0], theirs[1], &x, &y));
    close(c); usleep(50000);
    printf("its program let go of it: proc_pidfdinfo %d, pcblist_n %d\n", mine(from, to, &x, &y), table(from, to, 0, &x));
    close(s);
}
