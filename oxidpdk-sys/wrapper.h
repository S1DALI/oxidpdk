// SPDX-License-Identifier: MIT OR Apache-2.0 OR BSD-3-Clause
//
// wrapper.h: bindgen entry point and header of the C shim.

#ifndef OXIDPDK_WRAPPER_H
#define OXIDPDK_WRAPPER_H

#include <stdint.h>

/* DPDK build configuration. Normally injected by pkg-config's -include
 * flag; including it here keeps this header valid without that flag. */
#include <rte_config.h>

#include <rte_eal.h>
#include <rte_errno.h>
#include <rte_ethdev.h>
#include <rte_ether.h>
#include <rte_mbuf.h>
#include <rte_mempool.h>

int oxi_rte_errno(void);

uint16_t oxi_rte_eth_rx_burst(uint16_t port_id, uint16_t queue_id,
                              struct rte_mbuf **rx_pkts, uint16_t nb_pkts);

uint16_t oxi_rte_eth_tx_burst(uint16_t port_id, uint16_t queue_id,
                              struct rte_mbuf **tx_pkts, uint16_t nb_pkts);

void oxi_rte_pktmbuf_free(struct rte_mbuf *m);

int oxi_rte_mempool_full(const struct rte_mempool *mp);

#endif /* OXIDPDK_WRAPPER_H */
