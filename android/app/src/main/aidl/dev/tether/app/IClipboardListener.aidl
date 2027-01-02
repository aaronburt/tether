package dev.tether.app;

oneway interface IClipboardListener {
    void copied(String text) = 1;
}
