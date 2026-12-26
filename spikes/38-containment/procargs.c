#include <sys/sysctl.h>
#include <stdio.h>
#include <stdlib.h>
#include <errno.h>
#include <string.h>
int main(int c,char**v){int mib[3]={1,49,atoi(v[1])};static char b[1<<20];size_t n=sizeof b;int r=sysctl(mib,3,b,&n,0,0);
printf("r=%d errno=%d found=%d",r,r?errno:0,r?0:memmem(b,n,"SECRET33",8)!=0);
int m2[2]={1,2};char o[99];size_t k=99;r=sysctl(m2,2,o,&k,0,0);printf(" osrelease=%d\n",r);}
