package com.bridger.replays;

import java.nio.file.Path;
import java.util.Collections;
import java.util.List;

/** F8 opens a normal Minecraft screen, keeping game input out of the server while browsing. */
final class InGameMenu {
    private Object screen;
    private Object binding;
    private java.lang.reflect.Constructor<?> screenConstructor;
    private volatile boolean requested;
    private boolean keyWasDown, mouseWasDown, islands;
    private int page;
    private List<Path> files = Collections.emptyList();

    boolean open(Mc mc) {
        return screen != null && Mc.get(mc.field("Minecraft","currentScreen","m"),mc.mc) == screen;
    }
    void tick(Mc mc) {
        boolean down = mc.held(66); // F8
        boolean pressed = false;
        try {
            if (binding == null) binding = mc.cls("KeyBinding").getConstructor(String.class,int.class,String.class)
                .newInstance("BridgeTap library",66,"BridgeTap");
            pressed = (Boolean) Mc.call(mc.method("KeyBinding","isPressed","f"),binding);
        } catch (Exception unavailable) { pressed = down && !keyWasDown; }
        if ((requested || pressed || open(mc) && down && !keyWasDown) && mc.world() != null) {
            boolean explicit = requested;
            requested = false;
            try {
                if (open(mc)) close(mc);
                else if (explicit || Mc.get(mc.field("Minecraft","currentScreen","m"),mc.mc) == null) {
                    screen = newScreen(mc);
                    Mc.call(mc.method("Minecraft","displayGuiScreen","a",mc.cls("GuiScreen")),mc.mc,screen);
                    reload();
                    mouseWasDown = mc.held(-100);
                }
            } catch (Exception failed) {
                Log.warn("Could not open library screen",failed);
                Plugin.notify("§cCould not open BridgeTap menu: " + failed);
            }
        }
        keyWasDown = down;
    }
    void request() { requested = true; }
    private Object newScreen(Mc mc) throws Exception {
        if (screenConstructor == null) {
            String name="bridgetap/generated/LibraryScreen", parent=mc.cls("GuiScreen").getName().replace('.','/');
            org.objectweb.asm.ClassWriter writer=new org.objectweb.asm.ClassWriter(0);
            writer.visit(org.objectweb.asm.Opcodes.V1_8,org.objectweb.asm.Opcodes.ACC_PUBLIC,name,null,parent,null);
            org.objectweb.asm.MethodVisitor ctor=writer.visitMethod(org.objectweb.asm.Opcodes.ACC_PUBLIC,"<init>","()V",null,null);
            ctor.visitCode(); ctor.visitVarInsn(org.objectweb.asm.Opcodes.ALOAD,0);
            ctor.visitMethodInsn(org.objectweb.asm.Opcodes.INVOKESPECIAL,parent,"<init>","()V",false);
            ctor.visitInsn(org.objectweb.asm.Opcodes.RETURN); ctor.visitMaxs(1,1); ctor.visitEnd(); writer.visitEnd();
            screenConstructor=new ScreenLoader(mc.loader).define(name.replace('/','.'),writer.toByteArray()).getConstructor();
        }
        return screenConstructor.newInstance();
    }
    private static final class ScreenLoader extends ClassLoader {
        ScreenLoader(ClassLoader parent) { super(parent); }
        Class<?> define(String name,byte[] bytes) { return defineClass(name,bytes,0,bytes.length); }
    }
    private void close(Mc mc) {
        Mc.call(mc.method("Minecraft","displayGuiScreen","a",mc.cls("GuiScreen")),mc.mc,(Object)null);
        screen = null;
    }
    private void reload() throws Exception {
        files = islands ? Store.listIslands() : Store.listReplays();
        page = 0;
    }
    void render(Mc mc) {
        if (!open(mc)) return;
        Gl.init(mc.loader);
        java.util.List<Object[]> cache=Gl.saveCache();
        Gl.pushAttrib(Gl.GL_ALL_ATTRIB_BITS);
        try { renderContent(mc); }
        finally { Gl.popAttrib(); Gl.restoreCache(cache); }
    }
    private void renderContent(Mc mc) {
        int[] size = mc.screenSize(), mouse = mc.mousePosition();
        int width=Math.min(380,size[0]-12), left=(size[0]-width)/2, top=Math.max(6,(size[1]-248)/2);
        boolean held=mc.held(-100), click=held&&!mouseWasDown;
        mouseWasDown=held;
        Gl.disable(Gl.GL_DEPTH_TEST);
        mc.drawRect(0,0,size[0],size[1],0xA0000000);
        mc.drawRect(left,top,left+width,top+238,0xF0151D2C);
        mc.drawText("§bBridgeTap §fLibrary",left+12,top+10,0xFFFFFF);
        mc.drawText("§7F8 / Esc to close",left+width-115,top+10,0xFFFFFF);
        if (button(mc,left+10,top+28,110,20,"Replays",!islands,mouse,click)) switchTab(false);
        if (button(mc,left+126,top+28,110,20,"Islands",islands,mouse,click)) switchTab(true);
        if (button(mc,left+width-100,top+28,90,20,"Refresh",false,mouse,click)) {
            try { reload(); } catch(Exception failed) { Plugin.notify("§c"+failed.getMessage()); }
        }
        int end=Math.min(files.size(),page*5+5);
        if(files.isEmpty()) mc.drawText("§7No "+(islands?"islands":"replays")+" found.",left+12,top+70,0xFFFFFF);
        for(int i=page*5;i<end;i++) {
            int y=top+57+(i-page*5)*29;
            String name=Store.stem(files.get(i));
            while(mc.textWidth(name)>width-90 && name.length()>3) name=name.substring(0,name.length()-1);
            mc.drawText(name,left+12,y+7,0xFFFFFF);
            if(button(mc,left+width-67,y,55,23,islands?"Load":"Play",false,mouse,click)) {
                Path file=files.get(i);
                try {
                    close(mc);
                    if(islands) { Plugin.islands().place(mc,file,0,null); Plugin.notify("§bIsland §f"+Store.stem(file)+"§b loaded"); }
                    else Plugin.play(file,null);
                } catch(Exception failed) { Plugin.notify("§c"+failed.getMessage()); }
                return;
            }
        }
        if(button(mc,left+10,top+209,65,20,"Previous",false,mouse,click) && page>0) page--;
        mc.drawText("Page "+(page+1)+" / "+Math.max(1,(files.size()+4)/5),left+width/2-35,top+215,0xFFFFFF);
        if(button(mc,left+width-75,top+209,65,20,"Next",false,mouse,click) && (page+1)*5<files.size()) page++;
        Gl.enable(Gl.GL_DEPTH_TEST);
    }
    private void switchTab(boolean value) {
        islands=value;
        try { reload(); } catch(Exception failed) { Plugin.notify("§c"+failed.getMessage()); }
    }
    private boolean button(Mc mc,int x,int y,int w,int h,String text,boolean active,int[] mouse,boolean click) {
        boolean hover=mouse[0]>=x&&mouse[0]<x+w&&mouse[1]>=y&&mouse[1]<y+h;
        mc.drawRect(x,y,x+w,y+h,active?0xFF176B83:hover?0xFF35465E:0xFF263449);
        mc.drawText(text,x+(w-mc.textWidth(text))/2f,y+(h-8)/2f,0xFFFFFF);
        return click&&hover;
    }
}
