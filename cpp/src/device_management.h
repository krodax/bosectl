// DeviceManagement (block 4): list, connect and disconnect the headset's paired hosts.
//
// NOTES.md records the packet layouts and the device they were checked on.
// Removing a pairing ([4.3]) is deliberately not implemented.
#pragma once

#include <algorithm>
#include <array>
#include <cctype>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include "errors.h"
#include "protocol.h"
#include "transport.h"

namespace bmap::device_management {

using Mac = std::array<uint8_t, 6>;

inline constexpr uint8_t BLOCK = 4;
inline constexpr uint8_t CONNECT = 1;
inline constexpr uint8_t DISCONNECT = 2;
inline constexpr uint8_t LIST = 4;
inline constexpr uint8_t INFO = 5;

inline constexpr uint8_t FLAG_CONNECTED = 0x01;
inline constexpr uint8_t FLAG_THIS_HOST = 0x02;

/// A host the headset is paired with.
struct PairedHost {
    Mac mac;
    std::string name;
    bool connected;
    bool this_host;
};

/// Twelve hex digits, with or without colons.
inline Mac parse_mac(const std::string& text) {
    std::string hex;
    for (char c : text) {
        if (c != ':') hex += c;
    }
    if (hex.size() != 12 || !std::all_of(hex.begin(), hex.end(), [](unsigned char c) {
            return std::isxdigit(c) != 0;
        })) {
        throw std::invalid_argument("not a Bluetooth address: " + text);
    }
    Mac mac{};
    for (size_t i = 0; i < mac.size(); i++) {
        mac[i] = static_cast<uint8_t>(std::stoi(hex.substr(2 * i, 2), nullptr, 16));
    }
    return mac;
}

inline std::string format_mac(const Mac& mac) {
    char buf[18];
    snprintf(buf, sizeof(buf), "%02X:%02X:%02X:%02X:%02X:%02X",
             mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
    return buf;
}

/// [4.4] STATUS: one leading byte, then one 6-byte address per paired host.
inline std::vector<Mac> parse_list(const std::vector<uint8_t>& payload) {
    std::vector<Mac> macs;
    for (size_t i = 1; i + 6 <= payload.size(); i += 6) {
        Mac mac{};
        std::copy_n(payload.begin() + i, 6, mac.begin());
        macs.push_back(mac);
    }
    return macs;
}

/// [4.5] STATUS: address(6), flags(1), 2 bytes of unknown meaning, name.
inline PairedHost parse_info(const std::vector<uint8_t>& payload) {
    if (payload.size() < 9) throw device_error("short device info reply");
    Mac mac{};
    std::copy_n(payload.begin(), 6, mac.begin());
    std::string name(payload.begin() + 9, payload.end());
    name.erase(name.find_last_not_of('\0') + 1);
    return {mac, name, (payload[6] & FLAG_CONNECTED) != 0, (payload[6] & FLAG_THIS_HOST) != 0};
}

/// Works on an already connected BMAP transport.
class DeviceManager {
public:
    explicit DeviceManager(Transport& transport,
                           std::chrono::milliseconds pause = std::chrono::seconds(1))
        : transport_(transport), pause_(pause) {}

    std::vector<PairedHost> hosts() {
        std::vector<PairedHost> out;
        for (const auto& mac : parse_list(get(LIST))) out.push_back(host(mac));
        return out;
    }

    /// True once the headset reports the host as connected.
    bool connect(const Mac& mac) {
        std::vector<uint8_t> payload{0x00};
        payload.insert(payload.end(), mac.begin(), mac.end());
        return change(CONNECT, payload, mac, true, 12);
    }

    /// True once the headset reports the host as disconnected.
    bool disconnect(const Mac& mac) {
        if (host(mac).this_host) throw std::invalid_argument("refusing to disconnect this computer");
        return change(DISCONNECT, {mac.begin(), mac.end()}, mac, false, 8);
    }

    /// Disconnect every other host. Returns (disconnected, failed).
    std::pair<std::vector<PairedHost>, std::vector<PairedHost>> solo() {
        std::pair<std::vector<PairedHost>, std::vector<PairedHost>> out;
        for (const auto& h : hosts()) {
            if (!h.connected || h.this_host) continue;
            (disconnect(h.mac) ? out.first : out.second).push_back(h);
        }
        return out;
    }

private:
    std::vector<uint8_t> get(uint8_t func, const std::vector<uint8_t>& payload = {}) {
        auto packet = bmap_packet(BLOCK, func, Operator::Get, payload);
        for (int attempt = 0; attempt < 3; attempt++) {
            std::vector<uint8_t> data;
            try {
                data = transport_.send_recv_drain(packet);
            } catch (const timeout_error&) {
                continue;
            }
            for (const auto& r : parse_all_responses(data)) {
                if (r.fblock == BLOCK && r.func == func && r.op == Operator::Status) return r.payload;
            }
        }
        throw timeout_error("no answer to [" + std::to_string(BLOCK) + "." +
                            std::to_string(func) + "]");
    }

    PairedHost host(const Mac& mac) {
        return parse_info(get(INFO, {mac.begin(), mac.end()}));
    }

    bool change(uint8_t func, const std::vector<uint8_t>& payload, const Mac& mac,
                bool connected, int polls) {
        try {
            transport_.send_recv_drain(bmap_packet(BLOCK, func, Operator::Start, payload));
        } catch (const timeout_error&) {
            // the state below decides
        }
        for (int i = 0; i < polls; i++) {
            if (host(mac).connected == connected) return true;
            std::this_thread::sleep_for(pause_);
        }
        return false;
    }

    Transport& transport_;
    std::chrono::milliseconds pause_;
};

} // namespace bmap::device_management
