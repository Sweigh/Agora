- always publish new builds to "C:\Users\user\projects\New folder\Agora\publish"
- Document the known bug so we can avoid replicating it in the future.

## Fixed Issues

### API Rate Limit Lockup (Fixed)
**Issue:** The app would lock up when running continuous searches that hit the API rate limit, requiring forceful process termination and restart.

**Root Causes:**
1. **Blocking .Result call:** `MainCommand.OpenSearchTask()` used `.Result` on async operations, causing thread blocking
2. **Thread.Sleep in UI context:** `PoeApiService.ApplyCooldown()` used `Thread.Sleep()`, freezing the UI
3. **No cancellation support:** Rate limiter didn't support cancellation tokens, preventing request abort
4. **Race conditions:** Multiple concurrent requests could overwhelm the rate limiter

**Fix Applied:**
1. **Async/Await Pattern:** Replaced `.Result` with proper `await` in `MainCommand.OpenSearchTask()`
2. **Cancellation Support:** Added `CancellationToken` parameter throughout the request pipeline:
   - `RateLimiterService.ReserveRequestSlotAsync()` now accepts cancellation token
   - `NetService.SendHTTP()` propagates cancellation token
   - All `Task.Delay()` calls use cancellation tokens
3. **Request Serialization:** Added `_requestQueueSemaphore` to serialize requests and prevent race conditions
4. **Global Cancellation:** Emergency stop now cancels all pending requests via `_globalCancellationSource`
5. **Async Cooldown:** Replaced `Thread.Sleep()` with `await Task.Delay()` in `PoeApiService`

**Prevention:**
- Always use async/await properly, never `.Result` or `.Wait()`
- Always support cancellation tokens in async operations
- Never use `Thread.Sleep()` in UI applications
- Serialize concurrent API requests to prevent overwhelming rate limits

### JSON Serialization Error for Specific Items (Fixed)
**Issue:** App crashes with "JSON serialization error" when searching for certain items like "Sorrow Pace Vaal Greaves". Error shows problem with `System.Collections.Generic.List<System.Int32>` at line 32 in serialization process.

**Root Causes:**
1. **Missing Array Type Registration:** Source generator didn't have explicit registrations for `Stats[]` and `StatsFilters[]` array types
2. **Empty Array Initialization:** Using C# 12 collection expression `Stats[] stats = []` wasn't properly handled by source generator
3. **Null Elements in Arrays:** When filter lookup failed, null elements were left in arrays causing serialization issues

**Fix Applied:**
1. **Array Type Registration:** Added explicit `[JsonSerializable(typeof(Stats[]))]` and `[JsonSerializable(typeof(StatsFilters[]))]` to SourceGenerationContext
2. **Proper Array Initialization:** Replaced `Stats[] stats = []` with `Array.Empty<Stats>()` for better type inference
3. **Null-Safe Filter Processing:** Refactored to collect only valid filters in a List first, then create array from valid elements only

**Prevention:**
- Always register array types explicitly in source generation contexts
- Use `Array.Empty<T>()` instead of collection expressions for empty arrays when using source generation
- Process and validate collection elements before creating arrays for serialization