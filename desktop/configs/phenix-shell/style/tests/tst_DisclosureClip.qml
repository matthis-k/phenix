import QtQuick
import QtQuick.Shapes
import QtTest
import "../Phenix/Style" as Style

Rectangle {
    id: scene
    width: 256
    height: 176
    color: "#101018"

    Style.MotionPalette { id: palette; durationScale: 2 }

    Style.DisclosureFrame {
        id: disclosure
        x: 16.25
        y: 12.5
        width: 190
        height: implicitHeight
        palette: palette

        Item {
            width: parent.width
            height: implicitHeight
            implicitHeight: 128

            Rectangle { x: 12; y: 6; width: 12; height: 112; color: "#f46a80" }
            Text { x: 35; y: 84; text: "Details"; color: "#eeeeee"; font.pixelSize: 24 }

            Shape {
                x: 128.5
                y: 73.5
                width: 36
                height: 36
                scale: 1.15
                rotation: 17
                ShapePath {
                    strokeWidth: 3
                    strokeColor: "#3efa93"
                    fillColor: "#35c77b"
                    PathSvg { path: "M4 20 Q 15 -2 31 8 L 29 28 Q 9 44 4 20 Z" }
                }
            }
        }
    }

    Rectangle {
        x: 16
        y: disclosure.y + disclosure.height + 4
        width: disclosure.width
        height: 18
        color: "#394267"
    }

    TestCase {
        name: "DisclosureClip"
        when: windowShown

        function test_mixedContentStaysInsideDuringCloseAndReversal() {
            disclosure.expanded = true;
            tryCompare(disclosure, "progress", 1);
            // Verify the transformed Shape and solid element were actually
            // drawn before checking that they no longer paint below the clip.
            const open = grabImage(scene);
            verify(open.pixel(162, 107).g > 0.6, "Shape fixture did not render");
            verify(open.pixel(32, 113).r > 0.7, "Rectangle fixture did not render");
            tryVerify(() => !disclosure.contentItem.layer.enabled, 500, "Settled body should paint directly");

            let partial = 0;
            function inspect() {
                const before = disclosure.y + disclosure.height;
                const shot = grabImage(scene);
                const after = disclosure.y + disclosure.height;
                const tail = Math.ceil(Math.max(before, after)) + 2;
                for (let y = tail; y < shot.height; ++y) {
                    for (let x = 26; x < 198; x += 2) {
                        const pixel = shot.pixel(x, y);
                        if (pixel.r >= 0.35 || pixel.g >= 0.35 || pixel.b >= 0.55)
                            fail("Disclosure painted outside its bounds at " + x + "," + y);
                    }
                }
                if (disclosure.progress > 0 && disclosure.progress < 1)
                    ++partial;
            }

            disclosure.expanded = false;
            tryVerify(() => disclosure.progress < 0.85 && disclosure.progress > 0);
            compare(disclosure.contentItem.layer.enabled,
                    disclosure.GraphicsInfo.api === GraphicsInfo.Software);
            inspect();
            disclosure.expanded = true;
            for (let i = 0; i < 6; ++i) {
                wait(10);
                inspect();
            }
            disclosure.expanded = false;
            for (let i = 0; i < 19; ++i) {
                wait(14);
                inspect();
            }
            tryCompare(disclosure, "progress", 0);
            inspect();
            verify(partial >= 3, "Must sample actual intermediate frames");
            tryVerify(() => !disclosure.contentItem.layer.enabled, 500, "Closed body must release the layer");
        }
    }
}
