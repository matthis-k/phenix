package dev.phenix.canvas;

/** Select a bounded power-of-two image decode tier from projected pixel extent.
 * Document assets remain unchanged; callers may request the export tier. */
final class ImageSampling {
    private ImageSampling(){}
    static int exportTier(int width,int height,int maxEdge){
        if(width<=0||height<=0||maxEdge<=0)return 1;
        int edge=Math.max(width,height),sample=1;
        while(edge/sample>maxEdge&&sample<=Integer.MAX_VALUE/2)sample*=2;
        return sample;
    }
    static int viewportTier(int width,int height,double pixelWidth,double pixelHeight,int maxEdge){
        int minimum=exportTier(width,height,maxEdge);
        if(width<=0||height<=0||!Double.isFinite(pixelWidth)||!Double.isFinite(pixelHeight)||pixelWidth<=0||pixelHeight<=0)return minimum;
        // Keep 25% headroom for filtering, rotation and small zoom changes.
        double targetWidth=Math.max(1.,pixelWidth*1.25),targetHeight=Math.max(1.,pixelHeight*1.25);
        int sample=minimum;
        // A tier may be coarser than the export cap only if both source
        // dimensions still meet the projected resolution.
        while(sample<=Integer.MAX_VALUE/2){
            int next=sample*2;
            if(width/next<targetWidth||height/next<targetHeight)break;
            sample=next;
        }
        return sample;
    }
}
