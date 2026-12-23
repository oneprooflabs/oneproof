import { cronJobs } from "convex/server";
import { internal } from "./_generated/api";

const crons = cronJobs();
// The daily limit starts over at midnight UTC; see limits.ts.
crons.daily("resume waiting payments", { hourUTC: 0, minuteUTC: 1 }, internal.rounds.start);
export default crons;
