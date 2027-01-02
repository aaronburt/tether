package dev.tether.app;

import dev.tether.app.IClipboardListener;

interface IClipboardAccess {
    void destroy() = 16777114;
    void watch(IClipboardListener listener) = 1;
}
