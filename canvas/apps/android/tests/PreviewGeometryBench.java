package dev.phenix.canvas;

import java.util.Arrays;

/** Component reference, not a device frame-time benchmark. */
public final class PreviewGeometryBench {
    private static volatile PreviewGeometry.Summary sink;
    private static volatile int[] spanSink;
    private static long time(float[] vertices,int[] colors,PreviewGeometry.Summary prior,int keep,int iterations){
        long start=System.nanoTime();
        for(int i=0;i<iterations;i++)sink=PreviewGeometry.summarize(vertices,colors,prior,keep);
        return (System.nanoTime()-start)/iterations;
    }
    public static void main(String[] args){
        final int iterations=2000;
        for(int n:new int[]{2048,8192,32768}){
            float[] v=new float[n*2];int[] c=new int[n];
            for(int i=0;i<n;i++){v[2*i]=i;v[2*i+1]=(float)Math.sin(i*.01);c[i]=((i%127+128)<<24)|0x335577;}
            int keep=(n-32)*2;
            PreviewGeometry.Summary old=PreviewGeometry.summarize(Arrays.copyOf(v,keep),Arrays.copyOf(c,keep/2),null,0);
            PreviewGeometry.Summary full=PreviewGeometry.summarize(v,c,null,0);
            PreviewGeometry.Summary incremental=PreviewGeometry.summarize(v,c,old,keep);
            if(!Arrays.equals(full.blocks,incremental.blocks)||!Arrays.equals(full.alpha,incremental.alpha))throw new AssertionError("Different result");
            for(int i=0;i<3;i++){time(v,c,null,0,iterations);time(v,c,old,keep,iterations);}
            long[] a=new long[7],b=new long[7];
            for(int i=0;i<a.length;i++){
                if(i%2==0){a[i]=time(v,c,null,0,iterations);b[i]=time(v,c,old,keep,iterations);}
                else{b[i]=time(v,c,old,keep,iterations);a[i]=time(v,c,null,0,iterations);}
            }
            Arrays.sort(a);Arrays.sort(b);
            System.out.println("canvas_bench scenario=java_summary_full vertices="+n+" iterations="+iterations+" ns_per_op="+a[3]);
            System.out.println("canvas_bench scenario=java_summary_append vertices="+n+" iterations="+iterations+" ns_per_op="+b[3]);
            float left=n*.45f,right=n*.55f;
            int[] span=PreviewGeometry.visibleSpan(full,v.length,left,-2,right,2,2);
            for(int j=0;j<n;j++)if(v[j*2]+2>=left&&v[j*2]-2<=right&&(j*2<span[0]||j*2>=span[0]+span[1]))throw new AssertionError("Omitted point");
            long start=System.nanoTime();
            for(int i=0;i<iterations;i++)spanSink=PreviewGeometry.visibleSpan(full,v.length,left,-2,right,2,2);
            System.out.println("canvas_bench scenario=java_point_span vertices="+n+" submitted="+(span[1]/2)+" iterations="+iterations+" ns_per_op="+(System.nanoTime()-start)/iterations);
        }
    }
}
