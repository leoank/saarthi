/* What musl does not do for the programs before main, for the portable Linux build (../portable.nix, EXP-20261225-cyez13).
 *
 * Go's archive takes argc and argv, and behind them the environment, from what its constructor is called with. glibc passes
 * them to every constructor and musl passes nothing, so Go would read whatever is there and end with SIGSEGV. This
 * constructor finds them where the kernel put them, just before the environment (argc, argv[0..argc-1], NULL, environ...),
 * and starts Go with them; the build takes Go's own entry out of the archive's .init_array. */
extern char **environ;
extern void GO_ENTRY(long argc, char **argv);

/* musl says of the main thread's stack only what is mapped so far, 132 KB, and Cedar refuses to work with less than 100 KB
 * left, so the hub would not start. A stack once touched stays mapped. */
__attribute__((noinline)) static void grow_stack(void) {
  volatile char deep[1 << 20];
  for (long i = sizeof deep - 1; i >= 0; i -= 4096) deep[i] = 0;
}

__attribute__((constructor)) static void start(void) {
  grow_stack();
  long *end = (long *)environ - 1, argc = 0;
  while (end[-1 - argc] != argc) argc++;
  GO_ENTRY(argc, (char **)(end - argc));
}
