/* EXP-20261225-cyez13: what a libc says of the main thread's stack, which Cedar goes by (stacker::remaining_stack), as the
 * program begins, after a megabyte of it was touched, and in a thread of its own with 2 MB, as Rust's threads have. */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <sys/mman.h>

static void *say(void *when) {
  pthread_attr_t a; void *low; size_t size; char here;
  int r = pthread_getattr_np(pthread_self(), &a);
  pthread_attr_getstack(&a, &low, &size);
  printf("%-22s getattr %d, size %zu KB, left %ld KB\n", (char *)when, r, size / 1024, (long)(&here - (char *)low) / 1024);
  return 0;
}
__attribute__((noinline)) static void touch(void) {
  volatile char deep[1 << 20];
  for (long i = sizeof deep - 1; i >= 0; i -= 4096) deep[i] = 0;
}
int main(void) {
  say("at the start");
  touch();
  say("a megabyte touched");
  char *page = (char *)((unsigned long)&page & ~4095ul);
  void *r = mremap(page, 4096, 8192, 0);
  printf("mremap of a stack page %s, errno %d\n", r == MAP_FAILED ? "refused" : "done", errno);
  pthread_attr_t a; pthread_t t;
  pthread_attr_init(&a); pthread_attr_setstacksize(&a, 2 << 20);
  pthread_create(&t, &a, say, "a thread of 2 MB"); pthread_join(t, 0);
}
