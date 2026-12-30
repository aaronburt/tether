package dev.tether.app;

interface ISensitiveAccess {
    void destroy() = 16777114;
    boolean setAllowed(boolean allowed) = 1;
}
