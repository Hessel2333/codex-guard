// Use the installed SDK's rusage layout. Older systems still provide v4
// CPU time, physical footprint and wakeups, but no per-process energy.
#include <libproc.h>
#include <mach/mach_time.h>
#include <sys/resource.h>

struct guard_sample {
    uint64_t cpu_ns, footprint, wakeups, energy_nj;
};

int guard_read_sample(int pid, struct guard_sample *out) {
    mach_timebase_info_data_t scale;
    if (mach_timebase_info(&scale) != 0 || !scale.denom) return 0;
    rusage_info_current info = {0};
    int level = 4;
#ifdef RUSAGE_INFO_V6
    if (proc_pid_rusage(pid, RUSAGE_INFO_V6, (rusage_info_t *)&info) == 0) {
        level = 6;
        out->energy_nj = info.ri_energy_nj;
    } else
#endif
    if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&info) != 0) return 0;
    out->cpu_ns = (uint64_t)(((__uint128_t)info.ri_user_time + info.ri_system_time)
                            * scale.numer / scale.denom);
    out->footprint = info.ri_phys_footprint;
    out->wakeups = info.ri_interrupt_wkups;
    return level;
}
