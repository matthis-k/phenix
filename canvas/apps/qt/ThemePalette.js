.pragma library

var defaultSwatches = "@system"
var roles = [
    {key:"surface",label:"Surface"}, {key:"container",label:"Panel"},
    {key:"text",label:"Text"}, {key:"muted",label:"Secondary text"},
    {key:"accent",label:"Accent"}, {key:"outline",label:"Outline"}
]

var drawingRoles = [
    {key:"paper",label:"Default paper",fallback:"surface"},
    {key:"pencil",label:"Default pencil",fallback:"text"}
]

// Base is the drawing surface; Mantle and Crust layer the sidebar.
var light = {
    paper:"#eff1f5", pasteboard:"#ccd0da", surface:"#e6e9ef", container:"#dce0e8", text:"#4c4f69",
    // Latte Blue stays in the palette; text and controls use a deeper blue.
    muted:"#5c5f77", accent:"#1750c5", outline:"#bcc0cc"
}
var dark = {
    paper:"#1e1e2e", pasteboard:"#11111b", surface:"#181825", container:"#11111b", text:"#cdd6f4",
    muted:"#a6adc8", accent:"#89b4fa", outline:"#45475a"
}
// Catppuccin Palette v1.8.0, MIT: https://github.com/catppuccin/palette/blob/main/palette.json
// Official flavor and color order. These are drawing swatches, not appearance themes.
var builtInSwatches = [
    {key:"@catppuccin/latte",label:"Catppuccin Latte",colors:[
        "#dc8a78", "#dd7878", "#ea76cb", "#8839ef", "#d20f39", "#e64553", "#fe640b",
        "#df8e1d", "#40a02b", "#179299", "#04a5e5", "#209fb5", "#1e66f5", "#7287fd",
        "#4c4f69", "#5c5f77", "#6c6f85", "#7c7f93", "#8c8fa1", "#9ca0b0", "#acb0be",
        "#bcc0cc", "#ccd0da", "#eff1f5", "#e6e9ef", "#dce0e8"]},
    {key:"@catppuccin/frappe",label:"Catppuccin Frappé",colors:[
        "#f2d5cf", "#eebebe", "#f4b8e4", "#ca9ee6", "#e78284", "#ea999c", "#ef9f76",
        "#e5c890", "#a6d189", "#81c8be", "#99d1db", "#85c1dc", "#8caaee", "#babbf1",
        "#c6d0f5", "#b5bfe2", "#a5adce", "#949cbb", "#838ba7", "#737994", "#626880",
        "#51576d", "#414559", "#303446", "#292c3c", "#232634"]},
    {key:"@catppuccin/macchiato",label:"Catppuccin Macchiato",colors:[
        "#f4dbd6", "#f0c6c6", "#f5bde6", "#c6a0f6", "#ed8796", "#ee99a0", "#f5a97f",
        "#eed49f", "#a6da95", "#8bd5ca", "#91d7e3", "#7dc4e4", "#8aadf4", "#b7bdf8",
        "#cad3f5", "#b8c0e0", "#a5adcb", "#939ab7", "#8087a2", "#6e738d", "#5b6078",
        "#494d64", "#363a4f", "#24273a", "#1e2030", "#181926"]},
    {key:"@catppuccin/mocha",label:"Catppuccin Mocha",colors:[
        "#f5e0dc", "#f2cdcd", "#f5c2e7", "#cba6f7", "#f38ba8", "#eba0ac", "#fab387",
        "#f9e2af", "#a6e3a1", "#94e2d5", "#89dceb", "#74c7ec", "#89b4fa", "#b4befe",
        "#cdd6f4", "#bac2de", "#a6adc8", "#9399b2", "#7f849c", "#6c7086", "#585b70",
        "#45475a", "#313244", "#1e1e2e", "#181825", "#11111b"]}
]

function systemSwatches(darkScheme) {
    var key=darkScheme?"@catppuccin/mocha":"@catppuccin/latte"
    return builtInSwatches.find(p=>p.key===key)
}

function validHex(value) { return typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value) }
function luminance(value) {
    var channels = [1,3,5].map(i => {
        var c=parseInt(value.slice(i,i+2),16)/255
        return c<=0.04045 ? c/12.92 : Math.pow((c+0.055)/1.055,2.4)
    })
    return 0.2126*channels[0]+0.7152*channels[1]+0.0722*channels[2]
}
function contrast(a,b) {
    var x=luminance(a), y=luminance(b)
    return (Math.max(x,y)+0.05)/(Math.min(x,y)+0.05)
}
// Pick the stronger of black and white for text painted on an opaque accent.
function contrastInk(background) {
    return contrast(background,"#000000")>=contrast(background,"#ffffff")?"#000000":"#ffffff"
}
function validVariant(a) {
    return !!a && roles.every(r=>validHex(a[r.key])) &&
        drawingRoles.every(r=>a[r.key]===undefined||validHex(a[r.key])) &&
        contrast(a.pencil||a.text,a.paper||a.surface)>=4.5 &&
        ["text","muted","accent"].every(r=>
            contrast(a[r],a.surface)>=4.5 && contrast(a[r],a.container)>=4.5)
}
function hasTheme(palette) {
    return !!(palette && palette.appearance &&
        validVariant(palette.appearance.light) && validVariant(palette.appearance.dark))
}
function blend(a,b,fraction) {
    return "#"+[1,3,5].map(i=>Math.round(parseInt(a.slice(i,i+2),16)*(1-fraction)
        +parseInt(b.slice(i,i+2),16)*fraction).toString(16).padStart(2,"0")).join("")
}

function selectedSurface(theme) {
    for(var amount=0.20;amount>0;amount-=0.05){
        var candidate=blend(theme.surface,theme.accent,amount)
        if(Math.min(contrast(theme.text,candidate),contrast(theme.accent,candidate))>=4.5)
            return candidate
    }
    return theme.surface
}
