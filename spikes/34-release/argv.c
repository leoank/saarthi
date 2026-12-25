/* Go's c-archive takes argc and argv, and behind them the environment, from what its constructor is called with. glibc passes
 * them to every constructor and musl passes nothing. This one finds them where the kernel put them, just before the
 * environment (argc, argv[0..argc-1], NULL, environ...), and starts Go with them; Go's own entry is taken out of the
 * archive's .init_array (portable.nix). */
extern char **environ;
extern void GO_ENTRY(long argc, char **argv);

#ifdef GROW_STACK
/* musl says of the main thread's stack only what is mapped so far, 132 KB, and Cedar refuses to work with under 100 KB left
 * ("recursion limit"), so the hub does not start. A stack once touched stays mapped. */
__attribute__((noinline)) static void grow(void) {
  volatile char deep[1 << 20];
  for (long i = sizeof deep - 1; i >= 0; i -= 4096) deep[i] = 0;
}
#else
static void grow(void) {}
#endif

__attribute__((constructor)) static void start_go(void) {
  grow();
  long *end = (long *)environ - 1, argc = 0;
  while (end[-1 - argc] != argc) argc++;
  GO_ENTRY(argc, (char **)(end - argc));
}
