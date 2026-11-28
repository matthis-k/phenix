package dev.phenix.canvas;

import java.util.Arrays;
import java.util.Random;

public final class PreviewGeometryTest {
    private static void same(PreviewGeometry.Summary a,PreviewGeometry.Summary b){
        if(!Arrays.equals(a.blocks,b.blocks)||!Arrays.equals(a.alpha,b.alpha)||a.left!=b.left||a.top!=b.top||a.right!=b.right||a.bottom!=b.bottom||a.uniformAlpha!=b.uniformAlpha)
            throw new AssertionError("Incremental summary differs from full");
    }
    public static void main(String[] args){
        Random rng=new Random(17);
        for(boolean ribbon:new boolean[]{false,true}){
            float[] vertices=new float[4096];
            for(int i=0;i<vertices.length;i++)vertices[i]=rng.nextFloat()*200-100;
            int[] colors=ribbon?new int[vertices.length/2]:null;
            if(ribbon)Arrays.fill(colors,0x80335577);
            PreviewGeometry.Summary before=PreviewGeometry.summarize(vertices,colors,null,0);
            if(!before.uniformAlpha)throw new AssertionError("Uniform alpha");
            for(int keep:new int[]{0,2,510,512,514,1024,4094,4096}){
                for(int tail:new int[]{0,2,66,512,1026}){
                    if(keep+tail==0)continue;
                    float[] next=Arrays.copyOf(vertices,keep+tail);
                    for(int i=keep;i<next.length;i++)next[i]=rng.nextFloat()*300-150;
                    int[] nextColors=ribbon?new int[next.length/2]:null;
                    if(ribbon){
                        Arrays.fill(nextColors,0,keep/2,0x80ffffff); // RGB-only prefix change
                        for(int i=keep/2;i<nextColors.length;i++)nextColors[i]=(rng.nextInt(256)<<24)|0xffffff;
                    }
                    same(PreviewGeometry.summarize(next,nextColors,before,keep),PreviewGeometry.summarize(next,nextColors,null,0));
                }
            }
            if(ribbon){
                colors[200]=0x70335577;
                before=PreviewGeometry.summarize(vertices,colors,null,0);
                if(before.uniformAlpha)throw new AssertionError("Mixed alpha");
                same(PreviewGeometry.summarize(vertices,colors,before,vertices.length),before);
            }
        }
        // Long ordered batches: clip selection must retain every potentially
        // visible point, including the stroke margin and disjoint blocks.
        float[] ordered=new float[8192];
        for(int i=0;i<ordered.length;i+=2){ordered[i]=i/2;ordered[i+1]=0;}
        PreviewGeometry.Summary summary=PreviewGeometry.summarize(ordered,null,null,0);
        int[] span=PreviewGeometry.visibleSpan(summary,ordered.length,1000,-10,1200,10,2);
        if(span[1]>=ordered.length/4||span[1]==0)throw new AssertionError("Expected narrow span");
        for(int i=0;i<1000;i++){
            float left=rng.nextFloat()*5000-500,right=left+rng.nextFloat()*500;
            float top=rng.nextFloat()*20-10,bottom=top+rng.nextFloat()*20;
            float pad=rng.nextFloat()*20;
            span=PreviewGeometry.visibleSpan(summary,ordered.length,left,top,right,bottom,pad);
            for(int j=0;j<ordered.length;j+=2){
                boolean visible=ordered[j]+pad>=left&&ordered[j]-pad<=right&&ordered[j+1]+pad>=top&&ordered[j+1]-pad<=bottom;
                if(visible&&(j<span[0]||j>=span[0]+span[1]))throw new AssertionError("Visible point omitted");
            }
        }
        span=PreviewGeometry.visibleSpan(summary,ordered.length,Float.NaN,0,0,0,1);
        if(span[0]!=0||span[1]!=ordered.length)throw new AssertionError("Invalid clip must preserve all points");
        System.out.println("PreviewGeometryTest passed");
    }
}
