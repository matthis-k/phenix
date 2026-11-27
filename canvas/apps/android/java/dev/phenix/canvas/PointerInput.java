package dev.phenix.canvas;

import android.view.InputDevice;
import android.view.MotionEvent;
import org.json.JSONException;
import org.json.JSONObject;

/** Android adapter only. No tool identity, material behavior, or brush policy. */
final class PointerInput {
    private PointerInput(){}
    private static boolean supports(MotionEvent event,int axis){
        InputDevice device=event.getDevice();
        return device!=null && (device.getMotionRange(axis,event.getSource())!=null || device.getMotionRange(axis)!=null);
    }
    private static float axis(MotionEvent e,int axis,int index,int history){
        return history<0?e.getAxisValue(axis,index):e.getHistoricalAxisValue(axis,index,history);
    }
    static JSONObject sample(MotionEvent e,int index,int history,float density)throws JSONException{
        float x=axis(e,MotionEvent.AXIS_X,index,history);
        float y=axis(e,MotionEvent.AXIS_Y,index,history);
        float pressure=axis(e,MotionEvent.AXIS_PRESSURE,index,history);
        if(!Float.isFinite(x)||!Float.isFinite(y)||!Float.isFinite(pressure))return null;
        JSONObject value=new JSONObject().put("position",new JSONObject().put("x",x/density).put("y",y/density))
            .put("pressure",Math.max(0,Math.min(1,pressure)))
            .put("time_ms",history<0?e.getEventTime():e.getHistoricalEventTime(history));
        int type=e.getToolType(index);
        if((type==MotionEvent.TOOL_TYPE_STYLUS||type==MotionEvent.TOOL_TYPE_ERASER)&&supports(e,MotionEvent.AXIS_TILT)){
            float angle=axis(e,MotionEvent.AXIS_TILT,index,history);
            if(Float.isFinite(angle)){
                JSONObject tilt=new JSONObject().put("inclination",Math.max(0.,Math.min(Math.PI/2,angle)));
                if(supports(e,MotionEvent.AXIS_ORIENTATION)){
                    float direction=axis(e,MotionEvent.AXIS_ORIENTATION,index,history);
                    if(Float.isFinite(direction))tilt.put("azimuth",Math.atan2(Math.sin(direction),Math.cos(direction)));
                }
                value.put("tilt",tilt);
            }
        }
        return value;
    }
}
