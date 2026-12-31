package dev.tether.app;

import android.telecom.Connection;
import android.telecom.ConnectionRequest;
import android.telecom.ConnectionService;
import android.telecom.DisconnectCause;
import android.telecom.PhoneAccountHandle;
import android.telecom.TelecomManager;

public class AppCallConnections extends ConnectionService {
    static Runnable onRinging = () -> {};
    private static Connection current;

    @Override
    public Connection onCreateIncomingConnection(
        PhoneAccountHandle account, ConnectionRequest request) {
        Connection connection = new Connection() {
            @Override
            public void onShowIncomingCallUi() {
                onRinging.run();
            }
        };
        connection.setConnectionProperties(Connection.PROPERTY_SELF_MANAGED);
        connection.setAddress(request.getAddress(), TelecomManager.PRESENTATION_ALLOWED);
        connection.setRinging();
        current = connection;
        return connection;
    }

    static void hangUp() {
        if (current == null) return;
        current.setDisconnected(new DisconnectCause(DisconnectCause.MISSED));
        current.destroy();
        current = null;
    }
}
