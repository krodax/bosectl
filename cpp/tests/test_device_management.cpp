// Tests for DeviceManager with a fake headset. The addresses are made up.
#include "test_common.h"

#include <chrono>
#include <map>

#include "../src/bmap.h"

using namespace bmap;
namespace dm = bmap::device_management;

namespace {

const dm::Mac ME = {2, 0, 0, 0, 0, 1};
const dm::Mac PHONE = {2, 0, 0, 0, 0, 2};

std::vector<uint8_t> with_mac(std::vector<uint8_t> head, const dm::Mac& mac) {
    head.insert(head.end(), mac.begin(), mac.end());
    return head;
}

class FakeHeadset : public Transport {
public:
    std::map<dm::Mac, uint8_t> flags{{ME, 0x03}, {PHONE, 0x01}};
    std::vector<std::vector<uint8_t>> sent;
    int timeouts = 0;
    bool obeys = true;

    std::vector<uint8_t> send_recv(const std::vector<uint8_t>& p) override {
        sent.push_back(p);
        if (timeouts > 0) {
            timeouts--;
            throw timeout_error("No response: fake");
        }
        uint8_t func = p[1], op = p[2];
        std::vector<uint8_t> body(p.begin() + 4, p.end()), reply;
        if (op == 1 && func == dm::LIST) {
            reply = {3};
            for (const auto& [mac, f] : flags) reply.insert(reply.end(), mac.begin(), mac.end());
        } else {
            dm::Mac mac{};
            std::copy(body.end() - 6, body.end(), mac.begin());
            if (op != 1) {
                if (obeys) flags[mac] = func == dm::CONNECT ? 1 : 0;
                return {dm::BLOCK, func, 7, 0};
            }
            reply = body;
            reply.insert(reply.end(), {flags.at(mac), 2, 3, 'h', 'o', 's', 't'});
        }
        std::vector<uint8_t> out{dm::BLOCK, func, 3, static_cast<uint8_t>(reply.size())};
        out.insert(out.end(), reply.begin(), reply.end());
        return out;
    }

    std::vector<uint8_t> send_recv_drain(const std::vector<uint8_t>& p) override {
        return send_recv(p);
    }

    bool was_sent(const std::vector<uint8_t>& p) const {
        return std::find(sent.begin(), sent.end(), p) != sent.end();
    }
};

dm::DeviceManager manager(FakeHeadset& t) {
    return dm::DeviceManager(t, std::chrono::milliseconds(0));
}

} // namespace

TEST(device_management_parsers) {
    auto list = with_mac(with_mac({3}, ME), PHONE);
    ASSERT_TRUE(dm::parse_list(list) == (std::vector<dm::Mac>{ME, PHONE}));
    ASSERT_TRUE(dm::parse_list({}).empty());
    auto h = dm::parse_info({2, 0, 0, 0, 0, 2, 1, 2, 3, 'p', 0});
    ASSERT_TRUE(h.connected && !h.this_host && h.name == "p");
    bool threw = false;
    try { dm::parse_info(with_mac({}, PHONE)); }
    catch (const device_error&) { threw = true; }
    ASSERT_TRUE(threw);
}

TEST(device_management_mac_text) {
    ASSERT_TRUE(dm::parse_mac("02:00:00:00:00:02") == PHONE);
    ASSERT_TRUE(dm::parse_mac("020000000002") == PHONE);
    ASSERT_EQ(dm::format_mac({2, 0xab, 0, 0, 0, 0x0c}), std::string("02:AB:00:00:00:0C"));
    for (const char* bad : {"02:00:00:00:00", "02:00:00:00:00:02:03", "02:00:00:00:00:0g", "02 00 00 00 00 02", ""}) {
        bool threw = false;
        try { dm::parse_mac(bad); }
        catch (const std::invalid_argument&) { threw = true; }
        ASSERT_TRUE(threw);
    }
}

TEST(device_management_solo_disconnects_others_only_and_connect_restores) {
    FakeHeadset t;
    auto m = manager(t);
    auto [done, failed] = m.solo();
    ASSERT_EQ(done.size(), 1u);
    ASSERT_TRUE(done[0].mac == PHONE);
    ASSERT_TRUE(failed.empty());
    ASSERT_TRUE(t.was_sent(with_mac({4, 2, 5, 6}, PHONE)));
    ASSERT_TRUE(m.connect(PHONE));
    ASSERT_TRUE(t.was_sent(with_mac({4, 1, 5, 7, 0}, PHONE)));
}

TEST(device_management_never_disconnects_this_computer_or_removes_a_pairing) {
    FakeHeadset t;
    auto m = manager(t);
    bool threw = false;
    try { m.disconnect(ME); }
    catch (const std::invalid_argument&) { threw = true; }
    ASSERT_TRUE(threw);
    m.solo();
    for (const auto& p : t.sent) ASSERT_TRUE(p[1] != 3);
}

TEST(device_management_reports_a_host_that_does_not_change) {
    FakeHeadset t;
    t.obeys = false;
    auto m = manager(t);
    ASSERT_FALSE(m.disconnect(PHONE));
    auto [done, failed] = m.solo();
    ASSERT_TRUE(done.empty());
    ASSERT_EQ(failed.size(), 1u);
}

TEST(device_management_retries_a_get_three_times) {
    FakeHeadset t;
    t.timeouts = 2;
    ASSERT_EQ(manager(t).hosts().size(), 2u);
    FakeHeadset silent;
    silent.timeouts = 3;
    bool threw = false;
    try { manager(silent).hosts(); }
    catch (const timeout_error&) { threw = true; }
    ASSERT_TRUE(threw);
    ASSERT_EQ(silent.sent.size(), 3u);
}
