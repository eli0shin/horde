package com.eli0shin.horde;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.os.Handler;
import android.os.Looper;

final class Networks {
    private final ConnectivityManager manager;
    private final Watch used = new Watch();
    // Under a VPN such as Tailscale, a move from Wi-Fi to cellular changes only the network beneath it.
    private final Watch physical = new Watch();

    Networks(Context context) {
        manager = context.getSystemService(ConnectivityManager.class);
        Handler main = new Handler(Looper.getMainLooper());
        manager.registerDefaultNetworkCallback(used, main);
        NetworkRequest notVpn = new NetworkRequest.Builder()
            .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            .build();
        manager.registerBestMatchingNetworkCallback(notVpn, physical, main);
    }

    void stop() {
        manager.unregisterNetworkCallback(used);
        manager.unregisterNetworkCallback(physical);
    }

    private void changed() {
        boolean usable = used.usable && (!used.vpn || physical.handle != 0);
        HordeView.network(usable, used.handle, used.vpn ? physical.handle : 0);
    }

    private final class Watch extends ConnectivityManager.NetworkCallback {
        private long handle;
        private boolean vpn;
        private boolean usable;

        @Override
        public void onAvailable(Network network) {
            handle = network.getNetworkHandle();
        }

        @Override
        public void onCapabilitiesChanged(Network network, NetworkCapabilities capabilities) {
            vpn = capabilities.hasTransport(NetworkCapabilities.TRANSPORT_VPN);
        }

        // The last of the calls that follow onAvailable, so the network's capabilities are known.
        @Override
        public void onBlockedStatusChanged(Network network, boolean blocked) {
            usable = !blocked;
            changed();
        }

        @Override
        public void onLost(Network network) {
            if (network.getNetworkHandle() == handle) {
                handle = 0;
                usable = false;
                changed();
            }
        }
    }
}
