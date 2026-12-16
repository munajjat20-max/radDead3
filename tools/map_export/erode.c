// stream-power erosion (Cordonnier 2016 style): uplift + incision, river/sea cells are fixed base level
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#define N 512
#define NN (N*N)
static float h[NN],U[NN],base[NN]; static unsigned char fix[NN];
static int rec[NN],ord[NN],heap[NN]; static float A[NN],key[NN],len[NN]; static char seen[NN]; static int hn;
static void push(int c){int i=hn++;while(i){int p=(i-1)/2;if(key[heap[p]]<=key[c])break;heap[i]=heap[p];i=p;}heap[i]=c;}
static int pop(){int r=heap[0],c=heap[--hn],i=0;while(2*i+1<hn){int j=2*i+1;if(j+1<hn&&key[heap[j+1]]<key[heap[j]])j++;if(key[c]<=key[heap[j]])break;heap[i]=heap[j];i=j;}heap[i]=c;return r;}
int main(){
  if(fread(h,4,NN,stdin)!=NN||fread(U,4,NN,stdin)!=NN||fread(base,4,NN,stdin)!=NN||fread(fix,1,NN,stdin)!=NN)return 1;
  for(int i=0;i<NN;i++)if(fix[i])h[i]=base[i];
  for(int it=0;it<250;it++){
    int n=0;hn=0;
    for(int i=0;i<NN;i++){seen[i]=fix[i];if(fix[i]){key[i]=h[i];rec[i]=i;push(i);}}
    while(hn){int c=pop();ord[n++]=c;int x=c%N,y=c/N;
      for(int dy=-1;dy<=1;dy++)for(int dx=-1;dx<=1;dx++){int X=x+dx,Y=y+dy;if(X<0||Y<0||X>=N||Y>=N)continue;int d=Y*N+X;if(seen[d])continue;seen[d]=1;
        rec[d]=c;len[d]=(dx&&dy)?1.414f:1;key[d]=h[d]>key[c]?h[d]:key[c]+0.01f;push(d);}}
    for(int c=0;c<NN;c++){if(fix[c])continue;int x=c%N,y=c/N;float bs=0;
      for(int dy=-1;dy<=1;dy++)for(int dx=-1;dx<=1;dx++){int X=x+dx,Y=y+dy;if((!dx&&!dy)||X<0||Y<0||X>=N||Y>=N)continue;int d=Y*N+X;
        float L=(dx&&dy)?1.414f:1,s=(key[c]-key[d])/L*(0.5f+(float)rand()/RAND_MAX);if(s>bs){bs=s;rec[c]=d;len[c]=L;}}}
    int m=0,q=0;static int cnt[NN];for(int i=0;i<NN;i++)cnt[i]=0;for(int i=0;i<NN;i++)if(rec[i]!=i)cnt[rec[i]]++;
    for(int i=0;i<NN;i++)if(!cnt[i])ord[m++]=i;
    while(q<m){int c=ord[q++];if(rec[c]!=c&&--cnt[rec[c]]==0)ord[m++]=rec[c];}
    for(int i=0;i<NN/2;i++){int t=ord[i];ord[i]=ord[NN-1-i];ord[NN-1-i]=t;}
    for(int i=0;i<NN;i++)A[i]=1;
    for(int i=n-1;i>=0;i--){int c=ord[i];if(rec[c]!=c)A[rec[c]]+=A[c];}
    for(int i=0;i<n;i++){int c=ord[i];if(fix[c])continue;float f=0.06f*powf(A[c],0.45f)/len[c];h[c]=(h[c]+U[c]+f*h[rec[c]])/(1+f);}
    for(int y=1;y<N-1;y++)for(int x=1;x<N-1;x++){int c=y*N+x;if(fix[c])continue;
      float av=(h[c-1]+h[c+1]+h[c-N]+h[c+N])/4;h[c]+=0.12f*(av-h[c]);}
  }
  fwrite(h,4,NN,stdout);fwrite(A,4,NN,stdout);return 0;
}
