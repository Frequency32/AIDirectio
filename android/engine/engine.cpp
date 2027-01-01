// Between the app and llama.cpp. Lives in a process of its own that may neither use the internet nor open files: the
// model arrives as an already opened file, and only text goes back.
#include <jni.h>
#include <android/log.h>
#include <unistd.h>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>
#include "chat.h"
#include "common.h"
#include "llama.h"

namespace {
llama_model * model = nullptr;
llama_context * ctx = nullptr;
common_chat_templates_ptr templates;
std::atomic<bool> halt{false};
// What the model has in mind now, and a copy of its state at an earlier point. Some models (such as Qwen 3.5) can't
// forget only the end of a chat; they go back to the copy instead of reading everything again.
std::vector<llama_token> mind;
std::vector<uint8_t> copy_state;
size_t copy_at = 0;

double now() { return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now().time_since_epoch()).count(); }

void forget() {
    if (ctx) llama_memory_clear(llama_get_memory(ctx), true);
    mind.clear(); copy_state.clear(); copy_at = 0;
}

void close_all() {
    templates.reset(); mind.clear(); copy_state.clear(); copy_at = 0;
    if (ctx) { llama_free(ctx); ctx = nullptr; }
    if (model) { llama_model_free(model); model = nullptr; }
}

std::string bytes(JNIEnv * env, jbyteArray from) {
    std::string to(env->GetArrayLength(from), 0);
    env->GetByteArrayRegion(from, 0, (jsize) to.size(), (jbyte *) to.data());
    return to;
}
jbyteArray bytes(JNIEnv * env, const std::string & from) {
    jbyteArray to = env->NewByteArray((jsize) from.size());
    env->SetByteArrayRegion(to, 0, (jsize) from.size(), (const jbyte *) from.data());
    return to;
}

// Reads tokens into the model's mind. False if it was stopped or there is no room; then the mind is empty.
bool read(const std::vector<llama_token> & all, size_t from, size_t to) {
    const size_t step = llama_n_batch(ctx);
    while (from < to) {
        const size_t n = std::min(step, to - from);
        if (halt || llama_decode(ctx, llama_batch_get_one(const_cast<llama_token *>(all.data()) + from, (int32_t) n)) != 0) { forget(); return false; }
        mind.insert(mind.end(), all.begin() + from, all.begin() + from + n);
        from += n;
    }
    return true;
}

size_t shared(const std::vector<llama_token> & a, const std::vector<llama_token> & b) {
    size_t n = 0;
    while (n < a.size() && n < b.size() && a[n] == b[n]) n++;
    return n;
}

// Keeps as much as possible of what is already in mind, and says how much that is.
size_t rewind_to(size_t keep) {
    auto * memory = llama_get_memory(ctx);
    if (keep == mind.size()) return keep;
    if (llama_memory_seq_rm(memory, 0, (llama_pos) keep, -1)) { mind.resize(keep); if (copy_at > keep) copy_at = 0; return keep; }
    if (copy_at > 0 && copy_at <= keep && llama_state_seq_set_data_ext(ctx, copy_state.data(), copy_state.size(), 0, LLAMA_STATE_SEQ_FLAGS_PARTIAL_ONLY) == copy_state.size()
        && llama_memory_seq_rm(memory, 0, (llama_pos) copy_at, -1)) { mind.resize(copy_at); return copy_at; }
    forget();
    return 0;
}

void keep_copy() {
    copy_state.resize(llama_state_seq_get_size_ext(ctx, 0, LLAMA_STATE_SEQ_FLAGS_PARTIAL_ONLY));
    const size_t n = llama_state_seq_get_data_ext(ctx, copy_state.data(), copy_state.size(), 0, LLAMA_STATE_SEQ_FLAGS_PARTIAL_ONLY);
    copy_at = n == copy_state.size() ? mind.size() : 0;
}

// What a person wrote can't contain the model's own signs, such as the one that ends a message.
std::vector<llama_token> tokens(const common_chat_prompt & prompt) {
    std::vector<llama_token> all;
    for (const auto & part : prompt.parts) {
        const auto some = common_tokenize(llama_model_get_vocab(model), part.text, all.empty(), !part.is_input());
        all.insert(all.end(), some.begin(), some.end());
    }
    return all;
}

// Only whole letters: a token can end in the middle of one.
size_t whole(const std::string & text) {
    size_t n = text.size(), back = 0;
    while (back < 4 && back < n) {
        const unsigned char c = text[n - 1 - back];
        if ((c & 0xC0) == 0x80) { back++; continue; }
        const size_t need = c < 0x80 ? 1 : (c >> 5) == 6 ? 2 : (c >> 4) == 14 ? 3 : (c >> 3) == 30 ? 4 : 1;
        return need > back + 1 ? n - 1 - back : n;
    }
    return n;
}
}

#define NATIVE(type, name) extern "C" JNIEXPORT type JNICALL Java_aiditer_aid_engine_Native_##name

// Takes over the open file. Gives back an empty text, or a word for what went wrong.
NATIVE(jstring, load)(JNIEnv * env, jobject, jint fd, jint words, jint threads, jint threads_read, jboolean repack) {
    static const bool once = [] {
        llama_log_set([](ggml_log_level level, const char * text, void *) { if (level >= GGML_LOG_LEVEL_WARN) __android_log_write(ANDROID_LOG_WARN, "engine", text); }, nullptr);
        llama_backend_init();
        return true;
    }();
    (void) once;
    close_all(); halt = false;
    FILE * file = fdopen(fd, "rb");
    if (!file) { close(fd); return env->NewStringUTF("file"); }
    const char * wrong = "";
    try {
        auto p = llama_model_default_params();
        p.n_gpu_layers = 0;
        p.use_extra_bufts = repack;
        p.load_mode = LLAMA_LOAD_MODE_MMAP;
        p.progress_callback = [](float, void *) { return !halt.load(); };
        model = llama_model_load_from_file_ptr(file, p);
        if (!model) wrong = halt ? "stopped" : "model";
        else {
            auto c = llama_context_default_params();
            c.n_ctx = words; c.n_batch = 256; c.n_ubatch = 256; c.n_seq_max = 1;
            c.n_threads = threads; c.n_threads_batch = threads_read;
            c.abort_callback = [](void *) { return halt.load(); };
            ctx = llama_init_from_model(model, c);
            if (!ctx) wrong = "memory"; else templates = common_chat_templates_init(model, "");
        }
    } catch (const std::exception & e) {
        __android_log_write(ANDROID_LOG_WARN, "engine", e.what());
        wrong = "model";
    }
    fclose(file);
    if (*wrong) close_all();
    return env->NewStringUTF(wrong);
}

NATIVE(void, halt)(JNIEnv *, jobject) { halt = true; }
NATIVE(void, close)(JNIEnv *, jobject) { close_all(); }
NATIVE(jboolean, thinks)(JNIEnv *, jobject) { try { return templates && common_chat_templates_support_enable_thinking(templates.get()); } catch (...) { return false; } }

// roles: 0 the instructions, 1 the person, 2 the model. Calls heard(thinking, text) with each new piece. Gives back a word
// for how it ended, then how many tokens were in the question, already in mind, and written, and the milliseconds for
// reading and writing.
NATIVE(jstring, ask)(JNIEnv * env, jobject, jintArray roles, jobjectArray texts, jboolean think, jint most, jfloat heat, jobject heard) {
    halt = false;
    if (!ctx || !templates) return env->NewStringUTF("nothing");
    const jmethodID say = env->GetMethodID(env->GetObjectClass(heard), "heard", "([B[B)V");
    const char * end = "done";
    size_t asked = 0, kept = 0, written = 0;
    double reading = 0, writing = 0;
    llama_sampler * pick = nullptr;
    try {
        common_chat_templates_inputs in;
        const jsize n = env->GetArrayLength(roles);
        std::vector<jint> who(n);
        env->GetIntArrayRegion(roles, 0, n, who.data());
        for (jsize i = 0; i < n; i++) {
            auto one = (jbyteArray) env->GetObjectArrayElement(texts, i);
            common_chat_msg message;
            message.role = who[i] == 0 ? "system" : who[i] == 1 ? "user" : "assistant";
            message.content = bytes(env, one);
            env->DeleteLocalRef(one);
            in.messages.push_back(std::move(message));
        }
        in.enable_thinking = think;
        in.reasoning_format = COMMON_REASONING_FORMAT_AUTO;
        const auto * vocab = llama_model_get_vocab(model);
        // Tells thinking and answer apart while it is being written.
        common_chat_session follow(templates.get(), vocab, in);
        const auto all = tokens(follow.prompt());
        // Without the words that begin the answer: the next question has the same beginning up to here.
        in.add_generation_prompt = false;
        const size_t steady = std::min(shared(all, tokens(common_chat_templates_apply(templates.get(), in).prompt)), all.size() - 1);
        asked = all.size();
        if (asked + 64 > llama_n_ctx(ctx)) return env->NewStringUTF("long");
        const double began = now();
        kept = rewind_to(std::min(shared(all, mind), steady));
        bool good = true;
        if (kept < steady) { good = read(all, kept, steady); if (good) keep_copy(); }
        good = good && read(all, mind.size(), all.size());
        reading = now() - began;
        if (!good) return env->NewStringUTF(halt ? "stopped" : "memory");

        pick = llama_sampler_chain_init(llama_sampler_chain_default_params());
        llama_sampler_chain_add(pick, llama_sampler_init_top_k(40));
        llama_sampler_chain_add(pick, llama_sampler_init_top_p(0.95f, 1));
        llama_sampler_chain_add(pick, llama_sampler_init_min_p(0.05f, 1));
        llama_sampler_chain_add(pick, llama_sampler_init_temp(heat));
        llama_sampler_chain_add(pick, llama_sampler_init_dist(LLAMA_DEFAULT_SEED));
        std::string said, thought_sent, text_sent;
        common_chat_input fresh_words;
        auto tell = [&] {
            const auto message = follow.feed(fresh_words);
            fresh_words = {};
            auto fresh = [](const std::string & all_of_it, std::string & sent) {
                // What was sent stays sent, even if it would be read differently now.
                if (all_of_it.size() <= sent.size() || all_of_it.compare(0, sent.size(), sent) != 0) return std::string();
                std::string rest = all_of_it.substr(sent.size());
                rest.resize(whole(rest));
                sent += rest;
                return rest;
            };
            const auto a = fresh(message.reasoning_content, thought_sent), b = fresh(message.content, text_sent);
            if (a.empty() && b.empty()) return;
            auto ja = bytes(env, a), jb = bytes(env, b);
            env->CallVoidMethod(heard, say, ja, jb);
            env->DeleteLocalRef(ja); env->DeleteLocalRef(jb);
            if (env->ExceptionCheck()) { env->ExceptionClear(); halt = true; }
        };
        const double first = now();
        double told = 0;
        while (true) {
            if (halt) { end = "stopped"; break; }
            if ((int) written >= most || mind.size() + 1 >= llama_n_ctx(ctx)) { end = "length"; break; }
            llama_token next = llama_sampler_sample(pick, ctx, -1);
            if (llama_vocab_is_eog(vocab, next)) break;
            written++;
            const auto piece = common_token_to_piece(vocab, next, true);
            said += piece;
            bool over = false;
            for (const auto & stop : follow.additional_stops()) {
                const auto at = said.find(stop);
                if (!stop.empty() && at != std::string::npos) over = true;
            }
            if (over) break;
            fresh_words.append(piece, next);
            // At most 20 times a second: the text is read from its beginning each time.
            if (now() - told > 50) { tell(); told = now(); }
            if (llama_decode(ctx, llama_batch_get_one(&next, 1)) != 0) { end = halt ? "stopped" : "memory"; forget(); break; }
            mind.push_back(next);
        }
        writing = now() - first;
        tell();
    } catch (const std::exception & e) {
        __android_log_write(ANDROID_LOG_WARN, "engine", e.what());
        end = "answer"; forget();
    }
    if (pick) llama_sampler_free(pick);
    char result[160];
    snprintf(result, sizeof result, "%s %zu %zu %zu %.0f %.0f", end, asked, kept, written, reading, writing);
    return env->NewStringUTF(result);
}

// How fast it reads and writes: tokens per second for each, with so many threads.
NATIVE(jfloatArray, measure)(JNIEnv * env, jobject, jint threads, jint read_tokens, jint write_tokens) {
    float speed[2] = {0, 0};
    halt = false;
    if (ctx) {
        forget();
        const int before = llama_n_threads(ctx), before_read = llama_n_threads_batch(ctx);
        llama_set_n_threads(ctx, threads, threads);
        const int range = llama_vocab_n_tokens(llama_model_get_vocab(model));
        std::vector<llama_token> some(read_tokens);
        for (int i = 0; i < read_tokens; i++) some[i] = (i * 7919 + 1000) % std::min(range, 50000);
        double began = now();
        if (read(some, 0, some.size())) {
            speed[0] = (float) (read_tokens * 1000.0 / (now() - began));
            began = now();
            int n = 0;
            for (; n < write_tokens && !halt; n++) { llama_token one = some[n % some.size()]; if (llama_decode(ctx, llama_batch_get_one(&one, 1)) != 0) break; }
            speed[1] = (float) (n * 1000.0 / (now() - began));
        }
        forget();
        llama_set_n_threads(ctx, before, before_read);
    }
    auto to = env->NewFloatArray(2);
    env->SetFloatArrayRegion(to, 0, 2, speed);
    return to;
}
