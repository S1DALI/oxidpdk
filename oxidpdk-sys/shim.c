// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
// Non-inline wrappers for DPDK inline functions and macros, so Rust can call them.
#include "wrapper.h"

int oxi_rte_errno(void){
    return rte_errno;
}

uint16_t oxi_rte_eth_rx_burst(uint16_t port_id, uint16_t queue_id,
                              struct rte_mbuf **rx_pkts, uint16_t nb_pkts){
    return rte_eth_rx_burst(port_id, queue_id, rx_pkts, nb_pkts);
}

uint16_t oxi_rte_eth_tx_burst(uint16_t port_id, uint16_t queue_id,
                              struct rte_mbuf **tx_pkts, uint16_t nb_pkts){
    return rte_eth_tx_burst(port_id, queue_id, tx_pkts, nb_pkts);
}

void oxi_rte_pktmbuf_free(struct rte_mbuf *m){
    rte_pktmbuf_free(m);
}

int oxi_rte_mempool_full(const struct rte_mempool *mp){
    return rte_mempool_full(mp);
}
