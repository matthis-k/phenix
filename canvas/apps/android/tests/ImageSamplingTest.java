package dev.phenix.canvas;

public final class ImageSamplingTest {
    private static void eq(int expected,int actual){
        if(expected!=actual)throw new AssertionError("expected "+expected+", got "+actual);
    }
    public static void main(String[] args){
        eq(2,ImageSampling.exportTier(4096,2048,2048));
        eq(1,ImageSampling.exportTier(2048,512,2048));
        eq(2,ImageSampling.viewportTier(4096,2048,2000,1000,2048));
        eq(16,ImageSampling.viewportTier(4096,2048,200,100,2048));
        eq(2,ImageSampling.viewportTier(4096,2048,200,1000,2048));
        eq(2,ImageSampling.viewportTier(4096,2048,Double.NaN,100,2048));
        eq(1,ImageSampling.viewportTier(32,16,32,16,2048));
        eq(8,ImageSampling.viewportTier(32,16,2,1,2048));
        eq(2,ImageSampling.viewportTier(4096,2048,0,0,2048));
        for(int i=1;i<=5000;i+=17){
            int tier=ImageSampling.viewportTier(8000,2000,i,i/4.0,2048);
            if(tier<4||(tier&(tier-1))!=0)throw new AssertionError("Invalid tier");
            if(tier>4&&(8000/tier<i*1.25||2000/tier<i/4.0*1.25))throw new AssertionError("Undersampled");
        }
        System.out.println("ImageSamplingTest passed");
    }
}
