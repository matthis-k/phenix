package dev.phenix.canvas;

/** Derived summaries for append/replace-tail vertex buffers, independent of Android. */
final class PreviewGeometry {
    private static final int BLOCK=512; // floats, 256 vertices
    static final class Summary {
        final float[] blocks;
        final int[] alpha;
        final float left,top,right,bottom;
        final boolean uniformAlpha;
        Summary(float[] blocks,int[] alpha,float left,float top,float right,float bottom,boolean uniformAlpha){
            this.blocks=blocks;this.alpha=alpha;this.left=left;this.top=top;this.right=right;this.bottom=bottom;this.uniformAlpha=uniformAlpha;
        }
    }
    /** Caller guarantees that the retained coordinate/alpha prefix is exact.
     * RGB may change, since the summary only depends on alpha. */
    static Summary summarize(float[] vertices,int[] colors,Summary previous,int retainedFloats){
        if(vertices.length==0||vertices.length%2!=0||retainedFloats<0||retainedFloats>vertices.length||retainedFloats%2!=0||
           (colors!=null&&colors.length!=vertices.length/2))throw new IllegalArgumentException("Invalid vertex sequence");
        int count=(vertices.length+BLOCK-1)/BLOCK;
        float[] blocks=new float[count*4];int[] alpha=colors==null?null:new int[count];
        int reuse=previous==null||(previous.alpha==null)!=(alpha==null)?0:Math.min(retainedFloats/BLOCK,Math.min(count,previous.blocks.length/4));
        if(reuse>0){
            System.arraycopy(previous.blocks,0,blocks,0,reuse*4);
            if(alpha!=null)System.arraycopy(previous.alpha,0,alpha,0,reuse);
        }
        for(int block=reuse;block<count;block++){
            int start=block*BLOCK,end=Math.min(vertices.length,start+BLOCK);
            float left=vertices[start],right=left,top=vertices[start+1],bottom=top;
            int a=colors==null?-1:colors[start/2]>>>24;
            for(int i=start+2;i<end;i+=2){
                left=Math.min(left,vertices[i]);right=Math.max(right,vertices[i]);
                top=Math.min(top,vertices[i+1]);bottom=Math.max(bottom,vertices[i+1]);
                if(colors!=null&&(colors[i/2]>>>24)!=a)a=-1;
            }
            int p=block*4;blocks[p]=left;blocks[p+1]=top;blocks[p+2]=right;blocks[p+3]=bottom;
            if(alpha!=null)alpha[block]=a;
        }
        float left=blocks[0],top=blocks[1],right=blocks[2],bottom=blocks[3];
        boolean uniform=alpha==null||alpha[0]>=0;
        for(int i=1;i<count;i++){
            int p=i*4;
            left=Math.min(left,blocks[p]);top=Math.min(top,blocks[p+1]);right=Math.max(right,blocks[p+2]);bottom=Math.max(bottom,blocks[p+3]);
            if(alpha!=null&&alpha[i]!=alpha[0])uniform=false;
        }
        return new Summary(blocks,alpha,left,top,right,bottom,uniform);
    }

    /** Conservative contiguous range of potentially visible points. Keep
     * intermediate blocks too, so the renderer can issue one draw call
     * and preserve primitive order and compositing. */
    static int[] visibleSpan(Summary summary,int length,float left,float top,float right,float bottom,float pad){
        if(!Float.isFinite(left)||!Float.isFinite(top)||!Float.isFinite(right)||!Float.isFinite(bottom)||
           !Float.isFinite(pad)||pad<0||left>right||top>bottom)return new int[]{0,length};
        int first=-1,last=-1;
        for(int i=0;i<summary.blocks.length;i+=4){
            if(summary.blocks[i+2]+pad<left||summary.blocks[i]-pad>right||
               summary.blocks[i+3]+pad<top||summary.blocks[i+1]-pad>bottom)continue;
            if(first<0)first=i/4;
            last=i/4;
        }
        if(first<0)return new int[]{0,0};
        int start=first*BLOCK;
        return new int[]{start,Math.min(length,(last+1)*BLOCK)-start};
    }
}
